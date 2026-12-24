//! CLI 새 버전 확인 · 업데이트 시험 — 가짜 CLI 와 가짜 배포처. 실제 CLI 와 네트워크는 건드리지 않는다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_chat::{
    Accounts, AuthOutcome, Authorizer, CliUpdates, Home, News, Out, Runner, Web, engine_with,
};
use tting_task_manager_config::Config;
use tting_task_manager_secrets::MemoryStore;
use tting_task_manager_server_kit::NoticeSink;
use tting_task_manager_testkit::TestCtx;

const CLAUDE_LATEST: &str = "https://downloads.claude.ai/claude-code-releases/latest";
const CLAUDE_STABLE: &str = "https://downloads.claude.ai/claude-code-releases/stable";
const CODEX_NPM: &str = "https://registry.npmjs.org/@openai/codex/latest";
const CLAUDE_BREW: &str = "https://formulae.brew.sh/api/cask/claude-code.json";
const CODEX_FORMULA: &str = "https://formulae.brew.sh/api/formula/codex.json";

/// 가짜 CLI: `--version` 은 깔린 버전을, `update` 는 `next` 의 버전으로 바꾼다.
#[derive(Default)]
struct Clis {
    installed: Mutex<BTreeMap<&'static str, String>>,
    next: Mutex<BTreeMap<&'static str, String>>,
    grok_latest: Mutex<String>,
    /// 실행 파일의 자리. 없으면 이름만 안다
    places: BTreeMap<&'static str, PathBuf>,
    /// 패키지 관리자가 답하는 말. 앞부분이 맞는 첫 줄로 답한다
    tools: Mutex<Vec<(String, String)>>,
    calls: Mutex<Vec<String>>,
    /// 버전을 물을 때마다 화면이 「업데이트 중」으로 보는지 적어 둔다
    watch: Mutex<Option<Arc<CliUpdates>>>,
    updating_at_version: Mutex<Vec<bool>>,
    on_winget: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl Clis {
    fn with(installed: &[(&'static str, &str)]) -> Self {
        let list = installed.iter().map(|(k, v)| (*k, v.to_string()));
        Self {
            installed: Mutex::new(list.collect()),
            ..Default::default()
        }
    }
    fn at(mut self, bin: &'static str, link: PathBuf) -> Self {
        self.places.insert(bin, link);
        self
    }
    fn says(&self, command: impl Into<String>, answer: &str) {
        let mut tools = self.tools.lock().unwrap();
        tools.push((command.into(), answer.into()));
    }
    fn called(&self, what: &str) -> usize {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|c| c.as_str() == what).count()
    }
}

#[async_trait]
impl Runner for Clis {
    async fn run(
        &self,
        bin: &str,
        args: &[String],
        _stdin: Option<&str>,
        _t: Duration,
    ) -> AppResult<Out> {
        let line = format!("{bin} {}", args.join(" "));
        self.calls.lock().unwrap().push(line.clone());
        if let (Some(u), "claude --version") = (&*self.watch.lock().unwrap(), line.as_str()) {
            let shown = u.view("claude")["updating"] == true;
            self.updating_at_version.lock().unwrap().push(shown);
        }
        if let (Some(look), true) = (&*self.on_winget.lock().unwrap(), bin == "winget") {
            look();
        }
        let answer = {
            let tools = self.tools.lock().unwrap();
            let hit = tools.iter().find(|(c, _)| line.starts_with(c.as_str()));
            hit.map(|(_, a)| a.clone())
        };
        if let Some(stdout) = answer {
            return Ok(Out {
                ok: true,
                stdout,
                stderr: String::new(),
            });
        }
        let mut installed = self.installed.lock().unwrap();
        let Some((name, now)) = installed.get_key_value(bin).map(|(k, v)| (*k, v.clone())) else {
            return Err(AppError::unavailable(format!("fake: {line}")));
        };
        let stdout = match args[0].as_str() {
            "--version" if bin == "claude" => format!("{now} (Claude Code)\n"),
            "--version" if bin == "codex" => format!("codex-cli {now}\n"),
            "--version" => format!("{now}\n"),
            "update" if args.len() > 1 => {
                let latest = self.grok_latest.lock().unwrap().clone();
                format!(
                    r#"{{"currentVersion":"{now}","latestVersion":"{latest}","updateAvailable":true}}"#
                )
            }
            "update" => match self.next.lock().unwrap().remove(name) {
                Some(v) => {
                    installed.insert(name, v.clone());
                    format!("Checking for updates...\nSuccessfully updated to {v}\n\n")
                }
                None => {
                    return Ok(Out {
                        ok: false,
                        stdout: String::new(),
                        stderr: "Error: could not reach the release server\n".into(),
                    });
                }
            },
            _ => return Err(AppError::unavailable(format!("fake: {line}"))),
        };
        Ok(Out {
            ok: true,
            stdout,
            stderr: String::new(),
        })
    }
    fn has(&self, bin: &str) -> bool {
        self.installed.lock().unwrap().contains_key(bin)
    }
    fn path(&self, bin: &str) -> Option<PathBuf> {
        self.places.get(bin).cloned()
    }
}

/// 가짜 배포처: 주소마다 정해 둔 글. 없는 주소는 실패한다.
#[derive(Default)]
struct Pages(Mutex<BTreeMap<String, String>>);

impl Pages {
    fn put(&self, url: &str, text: &str) {
        self.0.lock().unwrap().insert(url.into(), text.into());
    }
}

#[async_trait]
impl Web for Pages {
    async fn get(&self, url: &str) -> AppResult<String> {
        let page = self.0.lock().unwrap().get(url).cloned();
        page.ok_or_else(|| AppError::unavailable(format!("fake: {url}")))
    }
}

struct Bed {
    _dir: tempfile::TempDir,
    home: std::path::PathBuf,
    clis: Arc<Clis>,
    pages: Arc<Pages>,
    updates: Arc<CliUpdates>,
}

fn bed(clis: Clis) -> Bed {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    let (clis, pages) = (Arc::new(clis), Arc::new(Pages::default()));
    let acc = Accounts::new(
        Home::new(&home),
        clis.clone(),
        Arc::new(MemoryStore::default()),
    );
    let updates = Arc::new(CliUpdates::new(
        Arc::new(acc),
        dir.path().join("cli-updates.json"),
        pages.clone(),
    ));
    Bed {
        _dir: dir,
        home,
        clis,
        pages,
        updates,
    }
}

fn out(provider: &'static str, version: &str, latest: &str) -> News {
    News::Out {
        provider,
        version: version.into(),
        latest: latest.into(),
    }
}

#[tokio::test]
async fn a_new_version_is_told_once_and_a_newer_one_again() {
    let b = bed(Clis::with(&[("claude", "2.1.354")]));
    b.pages.put(CLAUDE_LATEST, "2.1.355\n");
    assert_eq!(
        b.updates.check(None).await.unwrap(),
        [out("claude", "2.1.354", "2.1.355")]
    );
    assert_eq!(
        b.updates.check(None).await.unwrap(),
        [],
        "같은 버전은 한 번만"
    );
    let v = b.updates.view("claude");
    assert_eq!(
        (v["version"].as_str(), v["latest"].as_str()),
        (Some("2.1.354"), Some("2.1.355"))
    );
    assert_eq!(
        (v["behind"].as_bool(), v["updating"].as_bool()),
        (Some(true), Some(false))
    );
    assert!(b.updates.view("codex").is_null(), "없는 CLI 는 보지 않는다");
    assert_eq!(b.clis.called("codex --version"), 0);

    b.pages.put(CLAUDE_LATEST, "2.1.356\n");
    assert_eq!(
        b.updates.check(None).await.unwrap(),
        [out("claude", "2.1.354", "2.1.356")]
    );

    // 앱 밖에서 올렸다
    b.clis
        .installed
        .lock()
        .unwrap()
        .insert("claude", "2.1.356".into());
    assert_eq!(
        b.updates.check(None).await.unwrap(),
        [News::Current("claude")]
    );
    assert_eq!(b.updates.view("claude")["behind"], false);
}

#[tokio::test]
async fn each_cli_is_asked_where_it_publishes_its_versions() {
    let clis = Clis::with(&[
        ("claude", "2.1.354"),
        ("agy", "1.6.1"),
        ("codex", "0.178.0"),
        ("grok", "1.0.112"),
    ]);
    *clis.grok_latest.lock().unwrap() = "1.0.116".into();
    let b = bed(clis);
    std::fs::write(
        b.home.join(".claude/settings.json"),
        r#"{"autoUpdatesChannel":"stable"}"#,
    )
    .unwrap();
    b.pages.put(CLAUDE_LATEST, "2.1.355");
    b.pages.put(CLAUDE_STABLE, "2.1.352");
    b.pages
        .put(CODEX_NPM, r#"{"name":"@openai/codex","version":"0.179.0"}"#);
    let agy = format!(
        "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{}.json",
        match tting_task_manager_platform::platform_name() {
            "macos-arm64" => "darwin_arm64",
            "macos-x64" => "darwin_amd64",
            "linux-arm64" => "linux_arm64",
            "linux-x64" => "linux_amd64",
            "windows-arm64" => "windows_arm64",
            _ => "windows_amd64",
        }
    );
    b.pages.put(
        &agy,
        r#"{"version": "1.6.2", "url": "https://example.invalid/cli.tar.gz"}"#,
    );
    let news = b.updates.check(None).await.unwrap();
    assert_eq!(
        news,
        [
            News::Current("claude"),
            out("antigravity", "1.6.1", "1.6.2"),
            out("codex", "0.178.0", "0.179.0"),
            out("grok", "1.0.112", "1.0.116"),
        ],
        "stable 채널을 따르는 Claude Code 는 stable 의 버전과 견준다"
    );
    assert_eq!(b.clis.called("grok update --check --json"), 1);

    let only = b.updates.check(Some("codex")).await.unwrap();
    assert_eq!(only, [], "하나만 다시 본다");
    assert_eq!(b.clis.called("claude --version"), 1);
}

/// OS 의 구분자로 이은 `root` 아래의 자리.
fn under(root: &Path, at: &str) -> PathBuf {
    root.iter()
        .chain(at.split('/').map(AsRef::as_ref))
        .collect()
}

/// `root` 아래에 파일을 만든다.
fn put(root: &Path, at: &str, text: &str) -> PathBuf {
    let p = under(root, at);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, text).unwrap();
    p
}

/// `at` 에 `target` 을 가리키는 링크를 만든다. 대상은 `root` 아래의 새 파일이다.
fn link(root: &Path, at: &str, target: &str) -> PathBuf {
    let (target, at) = (put(root, target, ""), under(root, at));
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    tting_task_manager_platform::symlink_file(&target, &at).unwrap();
    at
}

struct Case<'a> {
    via: Option<&'static str>,
    provider: &'static str,
    bin: &'static str,
    place: PathBuf,
    /// 최신 버전을 아는 곳: 주소와 글, 또는 명령과 답
    page: Option<(&'static str, &'static str)>,
    tool: Vec<(String, &'a str)>,
    /// 화면에 보이는 명령
    shown: String,
    /// 앱이 돌린 명령
    ran: String,
}

#[tokio::test]
async fn how_it_was_installed_decides_where_to_ask_and_what_to_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = tting_task_manager_platform::canonicalize(dir.path()).unwrap();
    let r = root.as_path();
    let text = |at: &str| under(r, at).to_string_lossy().to_string();
    let codex = "node_modules/@openai/codex";
    let manifest = r#"{"version":"0.178.0"}"#;
    put(r, &format!("pnpm/global/5/{codex}/package.json"), manifest);
    put(
        r,
        &format!("bun/install/global/{codex}/package.json"),
        manifest,
    );
    put(r, &format!("roaming/{codex}/package.json"), manifest);
    put(r, ".grok/config.toml", "[cli]\ninstaller = \"npm\"\n");
    let mise_claude = put(r, "mise/installs/claude/2.1.354/claude", "");
    let mise_claude = mise_claude.to_string_lossy().to_string();
    let mise = text("tools/mise");
    let brew = put(r, "brew/bin/brew", "").to_string_lossy().to_string();
    let quiet =
        "--silent --accept-source-agreements --accept-package-agreements --disable-interactivity";
    let npm = |prefix: &str| {
        format!(
            "npm install -g --prefix {} @openai/codex@latest",
            text(prefix)
        )
    };
    let cases = [
        Case {
            via: Some("script"),
            provider: "claude",
            bin: "claude",
            place: link(
                r,
                ".local/bin/claude",
                ".local/share/claude/versions/2.1.354",
            ),
            page: Some((CLAUDE_LATEST, "2.1.355")),
            tool: vec![],
            shown: "claude update".into(),
            ran: "claude update".into(),
        },
        Case {
            via: Some("homebrew"),
            provider: "claude",
            bin: "claude",
            place: link(
                r,
                "brew/bin/claude",
                "brew/Caskroom/claude-code/2.1.354/claude",
            ),
            page: Some((
                CLAUDE_BREW,
                r#"{"token":"claude-code","version":"2.1.355"}"#,
            )),
            tool: vec![],
            shown: "brew upgrade --cask claude-code".into(),
            ran: format!("{brew} upgrade --cask claude-code"),
        },
        Case {
            via: Some("homebrew"),
            provider: "codex",
            bin: "codex",
            place: link(r, "brew/bin/codex", "brew/Cellar/codex/0.178.0/bin/codex"),
            page: Some((CODEX_FORMULA, r#"{"versions":{"stable":"0.179.0"}}"#)),
            tool: vec![],
            shown: "brew upgrade --formula codex".into(),
            ran: format!("{brew} upgrade --formula codex"),
        },
        Case {
            via: Some("npm"),
            provider: "codex",
            bin: "codex",
            place: link(
                r,
                "node/bin/codex",
                &format!("node/lib/{codex}/bin/codex.js"),
            ),
            page: Some((CODEX_NPM, r#"{"version":"0.179.0"}"#)),
            tool: vec![],
            shown: npm("node"),
            ran: npm("node"),
        },
        Case {
            via: Some("npm"),
            provider: "codex",
            bin: "codex",
            place: put(r, "roaming/codex.cmd", ""),
            page: Some((CODEX_NPM, r#"{"version":"0.179.0"}"#)),
            tool: vec![],
            shown: npm("roaming"),
            ran: npm("roaming"),
        },
        Case {
            via: Some("pnpm"),
            provider: "codex",
            bin: "codex",
            place: put(r, "pnpm/codex", ""),
            page: None,
            tool: vec![(
                "pnpm outdated -g --format json @openai/codex".into(),
                r#"{"@openai/codex":{"current":"0.178.0","latest":"0.179.0"}}"#,
            )],
            shown: "pnpm add -g @openai/codex@latest".into(),
            ran: "pnpm add -g @openai/codex@latest".into(),
        },
        Case {
            via: Some("bun"),
            provider: "codex",
            bin: "codex",
            place: put(r, "bun/bin/codex", ""),
            page: Some((CODEX_NPM, r#"{"version":"0.179.0"}"#)),
            tool: vec![],
            shown: "bun install -g @openai/codex@latest".into(),
            ran: "bun install -g @openai/codex@latest".into(),
        },
        Case {
            via: Some("mise"),
            provider: "claude",
            bin: "claude",
            place: link(r, "shims/claude", "tools/mise"),
            page: None,
            tool: vec![
                (format!("{mise} which --plugin claude"), "claude\n"),
                (format!("{mise} which claude"), mise_claude.as_str()),
                (format!("{mise} latest claude"), "2.1.355\n"),
            ],
            shown: "mise upgrade --bump claude".into(),
            ran: format!("{mise} upgrade --bump claude --yes"),
        },
        Case {
            via: Some("winget"),
            provider: "claude",
            bin: "claude",
            place: link(
                r,
                "WinGet/Links/claude.exe",
                "WinGet/Packages/Anthropic.ClaudeCode_Microsoft.Winget.Source_8wekyb3d8bbwe/claude.exe",
            ),
            page: None,
            tool: vec![(
                "winget show --id Anthropic.ClaudeCode --exact --versions".into(),
                "Found Claude Code [Anthropic.ClaudeCode]\nVersion\n-------\n2.1.355\n2.1.354\n",
            )],
            shown: "winget upgrade --id Anthropic.ClaudeCode --exact".into(),
            ran: format!("winget upgrade --id Anthropic.ClaudeCode --exact {quiet}"),
        },
        Case {
            via: None,
            provider: "grok",
            bin: "grok",
            place: link(r, ".grok/bin/grok", ".grok/bin/grok-1.0.112"),
            page: None,
            tool: vec![(
                "grok update --check".into(),
                r#"{"latestVersion":"1.0.116"}"#,
            )],
            shown: "grok update".into(),
            ran: "grok update".into(),
        },
    ];
    for c in cases {
        let (now, next) = match c.provider {
            "claude" => ("2.1.354", "2.1.355"),
            "codex" => ("0.178.0", "0.179.0"),
            _ => ("1.0.112", "1.0.116"),
        };
        let place = c.place.to_string_lossy().to_string();
        let b = bed(Clis::with(&[(c.bin, now)]).at(c.bin, c.place));
        if let Some((url, text)) = c.page {
            b.pages.put(url, text);
        }
        for (command, answer) in &c.tool {
            b.clis.says(command, answer);
        }
        let news = b.updates.check(None).await.unwrap();
        assert_eq!(news, [out(c.provider, now, next)], "{place}");
        let v = &b.updates.view(c.provider)["install"];
        assert_eq!(v["via"], json!(c.via), "{place}");
        assert_eq!(v["command"], c.shown, "{place}");
        assert_eq!(v["terminal"], false, "{place}");

        let bumped = b.clis.installed.lock().unwrap().insert(c.bin, next.into());
        assert_eq!(bumped.as_deref(), Some(now));
        b.clis.says(c.ran.clone(), "done\n");
        b.updates.begin(c.provider);
        let done = b.updates.update(c.provider).await.unwrap();
        assert!(done.changed() && done.idle.is_none(), "{place}");
        assert_eq!(b.clis.called(&c.ran), 1, "{place}");
    }
}

#[tokio::test]
async fn what_needs_the_administrator_is_left_to_the_terminal() {
    let b = bed(Clis::with(&[("claude", "2.1.354")]).at("claude", "/usr/bin/claude".into()));
    let said = "claude-code: /usr/bin/claude\n";
    b.clis.says("dpkg -S /usr/bin/claude", said);
    b.pages.put(CLAUDE_LATEST, "2.1.355");
    b.pages.put(CLAUDE_STABLE, "2.1.355");
    b.updates.check(None).await.unwrap();
    let command = "sudo apt update && sudo apt install --only-upgrade claude-code";
    assert_eq!(
        b.updates.view("claude")["install"],
        json!({"via": "apt", "path": "/usr/bin/claude", "command": command, "terminal": true})
    );
    b.updates.begin("claude");
    let refused = b.updates.update("claude").await.unwrap_err();
    assert!(refused.to_string().contains(command));
    assert_eq!(b.clis.called("claude update"), 0);
    assert_eq!(b.updates.view("claude")["updating"], false);
}

#[tokio::test]
async fn winget_gets_a_copy_to_replace_while_the_running_file_steps_aside() {
    let dir = tempfile::tempdir().unwrap();
    let package = "WinGet/Packages/Anthropic.ClaudeCode_x";
    let exe = put(dir.path(), &format!("{package}/claude.exe"), "running");
    let left = put(dir.path(), &format!("{package}/claude.exe.old.1"), "");
    let other = put(dir.path(), &format!("{package}/claude.exe.txt"), "");
    let b = bed(Clis::with(&[("claude", "2.1.354")]).at("claude", exe.clone()));
    let at_update = Arc::new(Mutex::new(Vec::new()));
    let (seen, folder) = (at_update.clone(), exe.parent().unwrap().to_path_buf());
    *b.clis.on_winget.lock().unwrap() = Some(Box::new(move || {
        let files = std::fs::read_dir(&folder).unwrap().flatten();
        seen.lock().unwrap().extend(files.map(|e| e.path()));
    }));
    b.clis.says("winget upgrade", "Successfully installed\n");
    b.updates.begin("claude");
    b.updates.update("claude").await.unwrap();
    let mut files = std::mem::take(&mut *at_update.lock().unwrap());
    files.retain(|f| *f != exe && *f != other);
    assert_eq!(files.len(), 1, "{files:?}");
    assert_ne!(files[0], left);
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "running");
    assert!(!files[0].exists() && !left.exists() && other.exists());
}

#[tokio::test]
async fn an_update_that_changes_nothing_hands_over_the_command() {
    let dir = tempfile::tempdir().unwrap();
    let place = link(
        dir.path(),
        "bin/claude",
        "Caskroom/claude-code/2.1.354/claude",
    );
    let b = bed(Clis::with(&[("claude", "2.1.354")]).at("claude", place));
    b.pages.put(CLAUDE_BREW, r#"{"version":"2.1.355"}"#);
    b.updates.check(None).await.unwrap();
    b.clis.says("brew upgrade", "Warning: already installed\n");
    b.updates.begin("claude");
    let done = b.updates.update("claude").await.unwrap();
    assert!(!done.changed());
    assert_eq!(
        done.idle.as_deref(),
        Some("brew upgrade --cask claude-code")
    );
}

#[tokio::test]
async fn a_cli_that_does_not_start_is_known_by_its_package() {
    let dir = tempfile::tempdir().unwrap();
    let package = "lib/node_modules/@openai/codex";
    let place = link(dir.path(), "bin/codex", &format!("{package}/bin/codex.js"));
    let manifest = format!("{package}/package.json");
    put(dir.path(), &manifest, r#"{"version":"0.114.0"}"#);
    let b = bed(Clis::with(&[("codex", "0.114.0")]).at("codex", place));
    b.clis.says("codex --version", "");
    b.pages.put(CODEX_NPM, r#"{"version":"0.180.0"}"#);
    assert_eq!(
        b.updates.check(None).await.unwrap(),
        [out("codex", "0.114.0", "0.180.0")]
    );
}

#[tokio::test]
async fn moving_to_another_installer_forgets_the_old_ones_version() {
    let b = bed(Clis::with(&[("claude", "2.1.354")]));
    b.pages.put(CLAUDE_LATEST, "2.1.357");
    b.updates.check(None).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let place = link(
        dir.path(),
        "bin/claude",
        "Caskroom/claude-code/2.1.354/claude",
    );
    let moved = Clis::with(&[("claude", "2.1.354")]).at("claude", place);
    let acc = Accounts::new(
        Home::new(&b.home),
        Arc::new(moved),
        Arc::new(MemoryStore::default()),
    );
    let seen = b._dir.path().join("cli-updates.json");
    let updates = CliUpdates::new(Arc::new(acc), seen, Arc::new(Pages::default()));
    updates.check(None).await.unwrap();
    assert_eq!(updates.view("claude")["latest"], Value::Null);
}

#[tokio::test]
async fn what_cannot_be_read_keeps_what_was_known() {
    let b = bed(Clis::with(&[("claude", "2.1.354")]));
    assert_eq!(
        b.updates.check(None).await.unwrap(),
        [News::Current("claude")],
        "배포처가 답하지 않는다"
    );
    let v = b.updates.view("claude");
    assert_eq!(
        (v["version"].as_str(), v["latest"].as_str()),
        (Some("2.1.354"), None)
    );

    b.pages.put(CLAUDE_LATEST, "2.1.355");
    b.updates.check(None).await.unwrap();
    b.pages
        .put(CLAUDE_LATEST, "<html>Service Unavailable</html>");
    assert_eq!(b.updates.check(None).await.unwrap(), []);
    assert_eq!(b.updates.view("claude")["latest"], "2.1.355");

    b.clis.installed.lock().unwrap().clear();
    assert_eq!(
        b.updates.check(None).await.unwrap(),
        [News::Current("claude")],
        "CLI 를 지웠다"
    );
    assert!(b.updates.view("claude").is_null());
}

#[tokio::test]
async fn update_runs_the_clis_own_command_and_reads_the_version_again() {
    let b = bed(Clis::with(&[("claude", "2.1.354"), ("agy", "1.6.1")]));
    b.pages.put(CLAUDE_LATEST, "2.1.355");
    b.updates.check(None).await.unwrap();

    b.clis
        .next
        .lock()
        .unwrap()
        .insert("claude", "2.1.355".into());
    assert!(b.updates.begin("claude"));
    assert!(!b.updates.begin("claude"), "한 번에 하나");
    assert_eq!(b.updates.view("claude")["updating"], true);
    *b.clis.watch.lock().unwrap() = Some(b.updates.clone());
    let done = b.updates.update("claude").await.unwrap();
    b.clis.watch.lock().unwrap().take();
    assert_eq!(
        *b.clis.updating_at_version.lock().unwrap(),
        [true],
        "새 버전을 읽을 때까지 업데이트 중이다"
    );
    assert!(done.changed());
    assert_eq!(
        (done.from.as_deref(), done.to.as_deref()),
        (Some("2.1.354"), Some("2.1.355"))
    );
    assert_eq!(done.said, "Successfully updated to 2.1.355");
    assert_eq!(b.clis.called("claude update"), 1);
    let v = b.updates.view("claude");
    assert_eq!(
        (v["behind"].as_bool(), v["updating"].as_bool()),
        (Some(false), Some(false))
    );

    assert!(b.updates.begin("antigravity"));
    let failed = b.updates.update("antigravity").await.unwrap();
    assert!(!failed.changed());
    assert_eq!(failed.said, "Error: could not reach the release server");
    assert_eq!(b.clis.called("agy update"), 1);
}

struct NoAuth;

#[async_trait]
impl Authorizer for NoAuth {
    async fn authorize(&self, _: &Config, source: &str, _: Option<&str>) -> AppResult<AuthOutcome> {
        Err(AppError::unavailable(format!("fake: {source}")))
    }
}

/// 알림 저장소 대신: 풀린 일만 적어 둔다.
#[derive(Default)]
struct Bell(Mutex<Vec<String>>);

impl NoticeSink for Bell {
    fn notice(&self, data: Value) -> Option<Value> {
        Some(data)
    }
    fn resolved(&self, subject: &str) {
        self.0.lock().unwrap().push(subject.into());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bell_tells_a_new_version_and_the_update_clears_it() {
    let dir = tempfile::tempdir().unwrap();
    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let clis = Clis::with(&[("grok", "1.0.112")]);
    *clis.grok_latest.lock().unwrap() = "1.0.116".into();
    let clis = Arc::new(clis);
    let acc = Accounts::new(
        Home::new(dir.path()),
        clis.clone(),
        Arc::new(MemoryStore::default()),
    );
    engine_with(&ctx, acc, Arc::new(NoAuth));
    let bell = Arc::new(Bell::default());
    ctx.events.set_notice_sink(bell.clone());
    let rpc = tting_task_manager_chat::rpc(ctx.clone());
    let mut events = ctx.events.subscribe();
    let mut notice = async |key: &str| loop {
        let ev = tokio::time::timeout(Duration::from_secs(20), events.recv()).await;
        let ev = ev.expect("notice").unwrap();
        if ev.kind == "notice" && ev.data["key"] == key {
            return ev.data;
        }
    };
    let grok = |v: &Value| {
        let list = v["providers"].as_array().unwrap();
        list.iter().find(|p| p["id"] == "grok").unwrap()["cli"].clone()
    };

    let seen = rpc
        .call("agents.check_cli_updates", json!({}))
        .await
        .unwrap();
    assert_eq!(
        grok(&seen),
        json!({"version": "1.0.112", "latest": "1.0.116", "behind": true, "updating": false, "checked_at": grok(&seen)["checked_at"],
            "install": {"via": null, "path": "grok", "command": "grok update", "terminal": false}})
    );
    let told = notice("server.notice.agent_cli_update").await;
    assert_eq!(told["vars"], json!({"cli": "Grok", "version": "1.0.116"}));
    assert_eq!(told["subject"], "cli_update:grok");
    assert_eq!(
        told["route"],
        json!({"screen": "settings", "tab": "models"})
    );
    // 앞 버전의 알림을 읽음으로 돌리고 새로 남긴다
    assert_eq!(
        std::mem::take(&mut *bell.0.lock().unwrap()),
        ["cli_update:grok"]
    );

    // 업데이트 명령이 실패하면 알림은 그대로 남는다
    rpc.call("agents.update_cli", json!({"provider": "grok"}))
        .await
        .unwrap();
    let failed = notice("server.notice.agent_cli_update_failed").await;
    assert_eq!(
        failed["vars"]["reason"],
        "Error: could not reach the release server"
    );
    assert!(
        !bell
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|s| s == "cli_update:grok")
    );

    clis.next.lock().unwrap().insert("grok", "1.0.116".into());
    rpc.call("agents.update_cli", json!({"provider": "grok"}))
        .await
        .unwrap();
    let done = notice("server.notice.agent_cli_updated").await;
    assert_eq!(done["vars"], json!({"cli": "Grok", "version": "1.0.116"}));
    assert!(
        bell.0
            .lock()
            .unwrap()
            .iter()
            .any(|s| s == "cli_update:grok")
    );
    let now = rpc.call("agents.overview", json!({})).await.unwrap();
    assert_eq!(
        (
            grok(&now)["version"].as_str(),
            grok(&now)["behind"].as_bool()
        ),
        (Some("1.0.116"), Some(false))
    );
    assert_eq!(grok(&now)["updating"], false);

    let missing = rpc
        .call("agents.update_cli", json!({"provider": "codex"}))
        .await;
    assert!(missing.is_err(), "깔리지 않은 CLI");
}
