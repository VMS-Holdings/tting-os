//! AI CLI 의 새 버전. 깔린 버전(`<cli> --version`)과 깔린 방식의 배포처가 알리는 최신 버전을 견주고, 그 방식의 업데이트 명령을 대신 돌린다.
//! 본 것은 `<data>/cli-updates.json` 에 두어 같은 버전을 한 번만 알린다.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};

use super::installs::{How, Install, Shown, bin, npm_package, system_channel};
use super::{Accounts, Out, PROVIDERS, argv, read_json, write_private};

const VERSION_TIMEOUT: Duration = Duration::from_secs(20);
const UPDATE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const OUTPUT_CHARS: usize = 400;

static VERSION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+)\.(\d+)\.(\d+)").expect("re"));

#[async_trait]
pub trait Web: Send + Sync {
    async fn get(&self, url: &str) -> AppResult<String>;
}

pub struct LiveWeb(reqwest::Client);

impl Default for LiveWeb {
    fn default() -> Self {
        Self(tting_task_manager_server_kit::http_client(VERSION_TIMEOUT))
    }
}

#[async_trait]
impl Web for LiveWeb {
    async fn get(&self, url: &str) -> AppResult<String> {
        let unavailable = |e: reqwest::Error| AppError::unavailable(e.without_url().to_string());
        let res = self.0.get(url).send().await.map_err(unavailable)?;
        let res = res.error_for_status().map_err(unavailable)?;
        res.text().await.map_err(unavailable)
    }
}

enum Latest {
    Text(String),
    /// JSON 의 이 자리 (JSON pointer)
    Json(String, &'static str),
    Ask {
        program: String,
        args: Vec<String>,
        read: fn(&str) -> Option<String>,
    },
    /// pnpm 이 받을 버전. 나온 지 얼마 안 된 버전은 pnpm 이 건너뛰므로 레지스트리와 다르다
    /// ref: https://pnpm.io/settings#minimumreleaseage
    Pnpm {
        home: PathBuf,
        package: &'static str,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    pub version: Option<String>,
    pub latest: Option<String>,
    /// 알림으로 알린 최신 버전
    pub told: Option<String>,
    pub checked_at: Option<DateTime<Utc>>,
    pub install: Option<Shown>,
}

impl Seen {
    pub fn behind(&self) -> bool {
        match (&self.latest, &self.version) {
            (Some(l), Some(v)) => newer(l, v),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum News {
    Out {
        provider: &'static str,
        version: String,
        latest: String,
    },
    /// 더 올릴 버전이 없다 (최신이거나 CLI 를 지웠다)
    Current(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Updated {
    pub from: Option<String>,
    pub to: Option<String>,
    /// CLI 가 마지막에 한 말
    pub said: String,
    /// 명령은 성공했는데 버전이 그대로면, 사람이 터미널에서 돌려 볼 명령
    pub idle: Option<String>,
}

impl Updated {
    pub fn changed(&self) -> bool {
        self.to.is_some() && self.from != self.to
    }
}

pub struct CliUpdates {
    acc: Arc<Accounts>,
    path: PathBuf,
    web: Arc<dyn Web>,
    updating: Mutex<Vec<&'static str>>,
    turn: tokio::sync::Mutex<()>,
}

fn version_in(text: &str) -> Option<String> {
    VERSION_RE.find(text).map(|m| m.as_str().to_string())
}

fn numbers(v: &str) -> Option<[u64; 3]> {
    let c = VERSION_RE.captures(v)?;
    Some([c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?])
}

fn newer(latest: &str, installed: &str) -> bool {
    match (numbers(latest), numbers(installed)) {
        (Some(l), Some(i)) => l > i,
        _ => false,
    }
}

fn json_version(text: &str, at: &str) -> Option<String> {
    let v: Value = serde_json::from_str(text).ok()?;
    version_in(v.pointer(at)?.as_str()?)
}

/// `winget show --versions` 의 표. 머리글은 OS 언어로 나와 줄 `---` 아래만 읽는다.
fn newest_in_table(text: &str) -> Option<String> {
    let rows = text.lines().map(str::trim);
    let mut rows = rows.skip_while(|l| !l.starts_with("---")).skip(1);
    let first = rows.by_ref().find_map(version_in)?;
    Some(
        rows.filter_map(version_in)
            .fold(first, |best, v| if newer(&v, &best) { v } else { best }),
    )
}

/// Antigravity 배포처가 쓰는 플랫폼 이름 (`darwin_arm64` · `windows_amd64`).
fn agy_platform(name: &str) -> String {
    let (os, arch) = name.split_once('-').unwrap_or((name, ""));
    let os = if os == "macos" { "darwin" } else { os };
    let arch = if arch == "x64" { "amd64" } else { arch };
    format!("{os}_{arch}")
}

impl CliUpdates {
    pub fn new(acc: Arc<Accounts>, path: PathBuf, web: Arc<dyn Web>) -> Self {
        Self {
            acc,
            path,
            web,
            updating: Mutex::default(),
            turn: tokio::sync::Mutex::new(()),
        }
    }

    fn load(&self) -> BTreeMap<String, Seen> {
        read_json(&self.path)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    fn save(&self, all: &BTreeMap<String, Seen>) -> AppResult<()> {
        let text = serde_json::to_string_pretty(all).map_err(AppError::internal)?;
        write_private(&self.path, &text)
    }

    /// 화면에 보이는 것. 한 번도 확인하지 않은 CLI 는 `Null`.
    pub fn views(&self) -> impl Fn(&str) -> Value + use<> {
        let all = self.load();
        let updating = self.updating.lock().expect("updating lock").clone();
        move |provider| match all.get(provider) {
            Some(s) => json!({
                "version": s.version,
                "latest": s.latest,
                "behind": s.behind(),
                "updating": updating.contains(&provider),
                "checked_at": s.checked_at,
                "install": s.install,
            }),
            None => Value::Null,
        }
    }

    pub fn view(&self, provider: &str) -> Value {
        self.views()(provider)
    }

    /// Claude Code 가 따르는 배포 채널 (설정 `autoUpdatesChannel`).
    fn claude_channel(&self) -> &'static str {
        let settings = read_json(&self.acc.home.claude.dir.join("settings.json"));
        match settings
            .as_ref()
            .and_then(|s| s["autoUpdatesChannel"].as_str())
        {
            Some("stable") => "stable",
            _ => "latest",
        }
    }

    async fn install_of(&self, provider: &'static str) -> Install {
        let tag = match provider {
            "claude" => self.claude_channel(),
            _ => "latest",
        };
        Install::find(self.acc.runner.as_ref(), provider, tag).await
    }

    /// 배포처마다 새 버전을 싣는 때와 번호가 다르다. 깔린 방식의 배포처에 묻는다.
    fn latest_of(&self, provider: &str, how: &How) -> Latest {
        let tag = self.claude_channel();
        match how {
            How::Homebrew { name, cask, .. } => {
                let (kind, at) = match cask {
                    true => ("cask", "/version"),
                    false => ("formula", "/versions/stable"),
                };
                let url = format!("https://formulae.brew.sh/api/{kind}/{name}.json");
                Latest::Json(url, at)
            }
            How::Npm { .. } | How::Pnpm { .. } | How::Bun { .. } => {
                let package = npm_package(provider).unwrap_or_default();
                let tag = if provider == "claude" { tag } else { "latest" };
                if let (How::Pnpm { home }, "latest") = (how, tag) {
                    let home = home.clone();
                    return Latest::Pnpm { home, package };
                }
                let url = format!("https://registry.npmjs.org/{package}/{tag}");
                Latest::Json(url, "/version")
            }
            How::Mise { bin, tool } => Latest::Ask {
                program: bin.to_string_lossy().to_string(),
                args: argv(&["latest", tool]),
                read: version_in,
            },
            How::Winget { id } => Latest::Ask {
                program: "winget".into(),
                args: argv(&[
                    "show",
                    "--id",
                    id,
                    "--exact",
                    "--versions",
                    "--accept-source-agreements",
                    "--disable-interactivity",
                ]),
                read: newest_in_table,
            },
            How::Apt | How::Dnf | How::Apk => claude_release(system_channel()),
            How::Script | How::Unknown => self.published(provider),
        }
    }

    fn published(&self, provider: &str) -> Latest {
        match provider {
            "claude" => claude_release(self.claude_channel()),
            // ref: https://antigravity.google/cli/install.sh
            "antigravity" => Latest::Json(
                format!(
                    "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{}.json",
                    agy_platform(tting_task_manager_platform::platform_name())
                ),
                "/version",
            ),
            "codex" => Latest::Json(
                "https://registry.npmjs.org/@openai/codex/latest".into(),
                "/version",
            ),
            _ => Latest::Ask {
                program: bin(provider).into(),
                args: argv(&["update", "--check", "--json"]),
                read: |text| json_version(text, "/latestVersion"),
            },
        }
    }

    async fn run(&self, program: &str, args: &[String]) -> AppResult<Out> {
        let runner = &self.acc.runner;
        runner.run(program, args, None, VERSION_TIMEOUT).await
    }

    async fn installed_version(&self, provider: &str, i: &Install) -> AppResult<String> {
        let said = self.run(bin(provider), &argv(&["--version"])).await;
        if let Some(v) = said.as_ref().ok().and_then(|o| version_in(&o.stdout)) {
            return Ok(v);
        }
        let packaged = i.package_version();
        packaged.and_then(|v| version_in(&v)).ok_or_else(|| {
            let none = || AppError::unavailable(format!("{}: no version", bin(provider)));
            said.err().unwrap_or_else(none)
        })
    }

    async fn latest_version(
        &self,
        provider: &str,
        i: &Install,
        installed: Option<&str>,
    ) -> AppResult<String> {
        let found = match self.latest_of(provider, &i.how) {
            Latest::Text(url) => version_in(&self.web.get(&url).await?),
            Latest::Json(url, at) => json_version(&self.web.get(&url).await?, at),
            Latest::Ask {
                program,
                args,
                read,
            } => read(&self.run(&program, &args).await?.stdout),
            Latest::Pnpm { home, package } => {
                let args = argv(&["outdated", "-g", "--format", "json", package]);
                let env = [("PNPM_HOME", home.to_string_lossy().to_string())];
                let runner = &self.acc.runner;
                let out = runner.run_env("pnpm", &args, &env, VERSION_TIMEOUT);
                let list: Option<Value> = serde_json::from_str(&out.await?.stdout).ok();
                list.and_then(|l| {
                    let newer = l[package]["latest"].as_str().and_then(version_in);
                    newer.or(installed.map(Into::into))
                })
            }
        };
        found.ok_or_else(|| AppError::unavailable(format!("{}: no latest version", bin(provider))))
    }

    /// 깔린 CLI 마다 버전을 다시 읽는다. 읽지 못한 값은 앞의 것을 그대로 둔다.
    pub async fn check(&self, only: Option<&str>) -> AppResult<Vec<News>> {
        let _g = self.turn.lock().await;
        let mut all = self.load();
        let mut news = Vec::new();
        for p in PROVIDERS {
            if only.is_some_and(|o| o != p) {
                continue;
            }
            if !self.acc.installed(p) {
                if all.remove(p).is_some() {
                    news.push(News::Current(p));
                }
                continue;
            }
            let install = self.install_of(p).await;
            let seen = all.entry(p.into()).or_default();
            let shown = install.shown();
            if seen.install.as_ref().is_some_and(|s| s.via != shown.via) {
                seen.latest = None;
            }
            seen.install = Some(shown);
            match self.installed_version(p, &install).await {
                Ok(v) => seen.version = Some(v),
                Err(e) => tracing::warn!(provider = p, error = %e, "cli version not read"),
            }
            let installed = seen.version.clone();
            match self.latest_version(p, &install, installed.as_deref()).await {
                Ok(v) => {
                    seen.latest = Some(v);
                    seen.checked_at = Some(Utc::now());
                }
                Err(e) => tracing::warn!(provider = p, error = %e, "latest cli version not read"),
            }
            if !seen.behind() {
                news.push(News::Current(p));
            } else if seen.told != seen.latest {
                seen.told = seen.latest.clone();
                news.push(News::Out {
                    provider: p,
                    version: seen.version.clone().unwrap_or_default(),
                    latest: seen.latest.clone().unwrap_or_default(),
                });
            }
        }
        self.save(&all)?;
        Ok(news)
    }

    /// 업데이트를 시작한다고 적는다. 이미 돌고 있으면 `false`.
    pub fn begin(&self, provider: &'static str) -> bool {
        let mut updating = self.updating.lock().expect("updating lock");
        let fresh = !updating.contains(&provider);
        if fresh {
            updating.push(provider);
        }
        fresh
    }

    /// CLI 의 업데이트 명령을 돌리고 버전을 다시 읽는다. `begin` 한 것은 새 버전을 적은 뒤에 끝낸다.
    pub async fn update(&self, provider: &'static str) -> AppResult<Updated> {
        let _g = self.turn.lock().await;
        let done = self.run_update(provider).await;
        let others = |p: &&str| *p != provider;
        self.updating.lock().expect("updating lock").retain(others);
        done
    }

    async fn run_update(&self, provider: &'static str) -> AppResult<Updated> {
        let install = self.install_of(provider).await;
        if install.needs_admin() {
            return Err(AppError::invalid(install.command()));
        }
        let step = install.step();
        tracing::info!(provider, command = install.command(), "cli update");
        if let Err(e) = install.step_aside() {
            tracing::warn!(provider, error = %e, "the running cli stays in the way of the update");
        }
        let runner = &self.acc.runner;
        let out = runner
            .run_env(&step.program, &step.argv(), &step.env, UPDATE_TIMEOUT)
            .await;
        install.sweep_aside();
        let out = out?;
        let mut all = self.load();
        let seen = all.entry(provider.into()).or_default();
        let from = seen.version.clone();
        if let Ok(v) = self.installed_version(provider, &install).await {
            seen.version = Some(v);
        }
        let to = seen.version.clone();
        self.save(&all)?;
        let by_manager = !matches!(install.how, How::Script | How::Unknown);
        let same = to.is_some() && from == to;
        let idle = (out.ok && by_manager && same).then(|| install.command());
        Ok(Updated {
            from,
            to,
            idle,
            said: tting_task_manager_scrub::scrubbed_line(&last_words(&out), OUTPUT_CHARS),
        })
    }
}

// ref: https://claude.ai/install.sh
fn claude_release(channel: &str) -> Latest {
    Latest::Text(format!(
        "https://downloads.claude.ai/claude-code-releases/{channel}"
    ))
}

/// 명령이 남긴 말 한 줄. 실패했으면 오류를 적은 첫 줄이다: npm 은 까닭을 먼저 적고 로그 파일 자리로 끝낸다.
fn last_words(out: &Out) -> String {
    let all = [out.stderr.as_str(), out.stdout.as_str()].into_iter();
    let lines = all.flat_map(str::lines).map(str::trim);
    let lines: Vec<&str> = lines.filter(|l| !l.is_empty()).collect();
    let error = |l: &&str| l.to_lowercase().contains("error");
    let first = lines.iter().position(error).filter(|_| !out.ok);
    let Some(i) = first else {
        return lines.last().copied().unwrap_or_default().into();
    };
    // WinGet 은 까닭을 다음 줄에 적는다
    let more = lines.get(i + 1).filter(|_| lines[i].ends_with(':'));
    more.map_or(lines[i].into(), |next| format!("{} {next}", lines[i]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_from_what_each_cli_prints() {
        assert_eq!(
            version_in("2.1.354 (Claude Code)").as_deref(),
            Some("2.1.354")
        );
        assert_eq!(version_in("codex-cli 0.179.0").as_deref(), Some("0.179.0"));
        assert_eq!(
            version_in("grok 1.0.116 (d45bc0d81417)").as_deref(),
            Some("1.0.116")
        );
        assert_eq!(version_in("1.6.2\n").as_deref(), Some("1.6.2"));
        assert_eq!(version_in("<html>not found</html>"), None);
    }

    #[test]
    fn a_version_is_newer_by_its_numbers_not_its_text() {
        assert!(newer("2.1.355", "2.1.354"));
        assert!(newer("0.180.0", "0.179.12"));
        assert!(newer("1.10.0", "1.9.9"));
        assert!(!newer("2.1.354", "2.1.354"));
        assert!(!newer("2.1.352", "2.1.354"), "채널이 뒤에 있다");
        assert!(!newer("", "2.1.354"));
    }

    #[test]
    fn the_newest_version_is_read_from_a_table_in_any_language() {
        let table = "  - \r\n찾음 Claude Code [Anthropic.ClaudeCode] 1.12.350\r\n버전\r\n-------\r\n2.1.96\r\n2.1.357\r\n2.1.355\r\n";
        assert_eq!(newest_in_table(table).as_deref(), Some("2.1.357"));
        assert_eq!(newest_in_table("No package found 1.2.3"), None);
    }

    #[test]
    fn the_reason_of_a_failure_is_its_first_error_line() {
        let out = |ok, stdout: &str, stderr: &str| Out {
            ok,
            stdout: stdout.into(),
            stderr: stderr.into(),
        };
        let npm = "npm warn old\nnpm error code EACCES\nnpm error A complete log of this run can be found in: /x.log\n";
        assert_eq!(last_words(&out(false, "", npm)), "npm error code EACCES");
        let done = out(true, "Checking\nUpdated to 2.1.355\n\n", "0 errors\n");
        assert_eq!(last_words(&done), "Updated to 2.1.355");
        assert_eq!(last_words(&out(false, "in use\n", "")), "in use");
        let winget = "Starting package install...\nAn unexpected error occurred while executing the command:\nThe file is in use.\n";
        assert_eq!(
            last_words(&out(false, winget, "")),
            "An unexpected error occurred while executing the command: The file is in use."
        );
    }

    #[test]
    fn antigravity_names_platforms_its_own_way() {
        assert_eq!(agy_platform("macos-arm64"), "darwin_arm64");
        assert_eq!(agy_platform("macos-x64"), "darwin_amd64");
        assert_eq!(agy_platform("windows-x64"), "windows_amd64");
        assert_eq!(agy_platform("linux-arm64"), "linux_arm64");
    }
}
