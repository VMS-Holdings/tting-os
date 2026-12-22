//! CLI 새 버전 확인 · 업데이트 시험 — 가짜 CLI 와 가짜 배포처. 실제 CLI 와 네트워크는 건드리지 않는다.

use std::collections::BTreeMap;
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
const CODEX_BREW: &str = "https://formulae.brew.sh/api/cask/codex.json";

/// 가짜 CLI: `--version` 은 깔린 버전을, `update` 는 `next` 의 버전으로 바꾼다.
#[derive(Default)]
struct Clis {
    installed: Mutex<BTreeMap<&'static str, String>>,
    next: Mutex<BTreeMap<&'static str, String>>,
    grok_latest: Mutex<String>,
    brew: bool,
    calls: Mutex<Vec<String>>,
    /// 버전을 물을 때마다 화면이 「업데이트 중」으로 보는지 적어 둔다
    watch: Mutex<Option<Arc<CliUpdates>>>,
    updating_at_version: Mutex<Vec<bool>>,
}

impl Clis {
    fn with(installed: &[(&'static str, &str)]) -> Self {
        let list = installed.iter().map(|(k, v)| (*k, v.to_string()));
        Self {
            installed: Mutex::new(list.collect()),
            ..Default::default()
        }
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
    fn is_homebrew(&self, _bin: &str) -> bool {
        self.brew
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

#[tokio::test]
async fn homebrew_codex_is_compared_with_the_cask() {
    let clis = Clis {
        brew: true,
        ..Clis::with(&[("codex", "0.178.0")])
    };
    let b = bed(clis);
    b.pages.put(CODEX_NPM, r#"{"version":"0.179.0"}"#);
    b.pages
        .put(CODEX_BREW, r#"{"token":"codex","version":"0.178.0"}"#);
    assert_eq!(
        b.updates.check(None).await.unwrap(),
        [News::Current("codex")]
    );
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
        json!({"version": "1.0.112", "latest": "1.0.116", "behind": true, "updating": false, "checked_at": grok(&seen)["checked_at"]})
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
