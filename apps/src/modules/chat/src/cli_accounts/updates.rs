//! AI CLI 의 새 버전. 깔린 버전(`<cli> --version`)과 배포처가 알리는 최신 버전을 견주고, CLI 의 업데이트 명령을 대신 돌린다.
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
    /// JSON 의 이 필드
    Json(String, &'static str),
    /// CLI 가 스스로 확인해 JSON 의 이 필드로 답한다
    Cli(&'static [&'static str], &'static str),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    pub version: Option<String>,
    pub latest: Option<String>,
    /// 알림으로 알린 최신 버전
    pub told: Option<String>,
    pub checked_at: Option<DateTime<Utc>>,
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

fn bin(provider: &str) -> &str {
    match provider {
        "antigravity" => "agy",
        other => other,
    }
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

    fn latest_of(&self, provider: &str) -> Latest {
        match provider {
            // ref: https://claude.ai/install.sh
            "claude" => Latest::Text(format!(
                "https://downloads.claude.ai/claude-code-releases/{}",
                self.claude_channel()
            )),
            // ref: https://antigravity.google/cli/install.sh
            "antigravity" => Latest::Json(
                format!(
                    "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{}.json",
                    agy_platform(tting_task_manager_platform::platform_name())
                ),
                "version",
            ),
            // Homebrew 는 새 버전을 늦게 싣는다. ref: https://github.com/openai/codex/blob/main/codex-rs/tui/src/updates.rs
            "codex" if self.acc.runner.is_homebrew("codex") => Latest::Json(
                "https://formulae.brew.sh/api/cask/codex.json".into(),
                "version",
            ),
            "codex" => Latest::Json(
                "https://registry.npmjs.org/@openai/codex/latest".into(),
                "version",
            ),
            _ => Latest::Cli(&["update", "--check", "--json"], "latestVersion"),
        }
    }

    async fn run(&self, provider: &str, args: &[&str], timeout: Duration) -> AppResult<Out> {
        let args = argv(args);
        self.acc
            .runner
            .run(bin(provider), &args, None, timeout)
            .await
    }

    async fn installed_version(&self, provider: &str) -> AppResult<String> {
        let out = self.run(provider, &["--version"], VERSION_TIMEOUT).await?;
        version_in(&out.stdout)
            .ok_or_else(|| AppError::unavailable(format!("{}: no version", bin(provider))))
    }

    async fn latest_version(&self, provider: &str) -> AppResult<String> {
        let field = |text: &str, key: &str| {
            let v: Value = serde_json::from_str(text).unwrap_or_default();
            v[key].as_str().and_then(version_in)
        };
        let found = match self.latest_of(provider) {
            Latest::Text(url) => version_in(&self.web.get(&url).await?),
            Latest::Json(url, key) => field(&self.web.get(&url).await?, key),
            Latest::Cli(args, key) => field(
                &self.run(provider, args, VERSION_TIMEOUT).await?.stdout,
                key,
            ),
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
            let seen = all.entry(p.into()).or_default();
            match self.installed_version(p).await {
                Ok(v) => seen.version = Some(v),
                Err(e) => tracing::warn!(provider = p, error = %e, "cli version not read"),
            }
            match self.latest_version(p).await {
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

    async fn run_update(&self, provider: &str) -> AppResult<Updated> {
        let out = self.run(provider, &["update"], UPDATE_TIMEOUT).await?;
        let mut all = self.load();
        let seen = all.entry(provider.into()).or_default();
        let from = seen.version.clone();
        if let Ok(v) = self.installed_version(provider).await {
            seen.version = Some(v);
        }
        let to = seen.version.clone();
        self.save(&all)?;
        let said = [out.stderr.as_str(), out.stdout.as_str()]
            .into_iter()
            .flat_map(str::lines)
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .unwrap_or_default();
        Ok(Updated {
            from,
            to,
            said: tting_task_manager_scrub::scrubbed_line(said, OUTPUT_CHARS),
        })
    }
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
    fn antigravity_names_platforms_its_own_way() {
        assert_eq!(agy_platform("macos-arm64"), "darwin_arm64");
        assert_eq!(agy_platform("macos-x64"), "darwin_amd64");
        assert_eq!(agy_platform("windows-x64"), "windows_amd64");
        assert_eq!(agy_platform("linux-arm64"), "linux_arm64");
    }
}
