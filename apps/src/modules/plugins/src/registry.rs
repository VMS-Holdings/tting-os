//! 레지스트리 `registry.json`: 받기 · 서명 확인 · serial 역행 거절 · 묶음 고르기.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult, vars};
use tting_task_manager_config::plugin_repo_names;

use crate::manifest::MANIFEST_VERSIONS;

pub const DEFAULT_API: &str = "https://api.github.com";
pub const DEFAULT_DOWNLOAD: &str = "https://github.com";
const FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Registry {
    pub schema: u64,
    pub serial: u64,
    #[serde(default)]
    pub generated_at: String,
    pub repo: String,
    #[serde(default)]
    pub plugins: Vec<RegPlugin>,
    #[serde(default)]
    pub delisted: Vec<Delisted>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegPlugin {
    pub id: String,
    #[serde(default = "stable")]
    pub channel: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub name: BTreeMap<String, String>,
    #[serde(default)]
    pub description: BTreeMap<String, String>,
    #[serde(default)]
    pub versions: Vec<RegVersion>,
}

fn stable() -> String {
    "stable".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegVersion {
    pub version: String,
    #[serde(rename = "manifestVersion")]
    pub manifest_version: u64,
    #[serde(rename = "minAppVersion", default)]
    pub min_app_version: Option<String>,
    #[serde(default)]
    pub assets: BTreeMap<String, Asset>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Asset {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Delisted {
    pub id: String,
    #[serde(default)]
    pub reason: String,
}

/// 받은 원문과 서명 (캐시도 이 모양으로 두고 읽을 때마다 다시 확인한다).
#[derive(Debug, Clone)]
pub struct Signed {
    pub text: String,
    pub signature: String,
}

/// `a` 가 `b` 보다 새 버전인가 (`x.y.z` 숫자 비교).
pub fn newer(a: &str, b: &str) -> bool {
    parse_ver(a) > parse_ver(b)
}

fn parse_ver(v: &str) -> (u64, u64, u64) {
    let mut it = v.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
    )
}

/// 레지스트리가 적은 `found` 가 설정한 저장소 `repo` 인가. 우리 저장소는 이름을 바꾸기 전의 이름도 같은 저장소다.
pub fn same_repo(found: &str, repo: &str) -> bool {
    plugin_repo_names(repo)
        .iter()
        .any(|n| n.eq_ignore_ascii_case(found))
}

/// 서명 · 형식 · 레포 · serial 을 확인한다. `floor` 는 이미 믿은 serial (그보다 작으면 거절).
pub fn verify(
    signed: &Signed,
    keys: &[&str],
    repo: &str,
    floor: Option<u64>,
) -> AppResult<Registry> {
    let sig = minisign_verify::Signature::decode(&signed.signature).map_err(|_| sig_error())?;
    let ok = keys.iter().any(|k| {
        minisign_verify::PublicKey::from_base64(k)
            .ok()
            .is_some_and(|pk| pk.verify(signed.text.as_bytes(), &sig, false).is_ok())
    });
    if !ok {
        return Err(sig_error());
    }
    let reg: Registry = serde_json::from_str(&signed.text).map_err(|e| {
        AppError::invalid(format!("registry.json: {e}"))
            .with_key("server.error.plugin_registry_invalid", Default::default())
    })?;
    if reg.schema != 1 {
        return Err(AppError::invalid(format!("registry schema {}", reg.schema))
            .with_key("server.error.plugin_registry_invalid", Default::default()));
    }
    if !same_repo(&reg.repo, repo) {
        return Err(
            AppError::forbidden(format!("registry repo {} ≠ {repo}", reg.repo))
                .with_key("server.error.plugin_registry_repo", vars(&[("repo", repo)])),
        );
    }
    if let Some(f) = floor
        && reg.serial < f
    {
        return Err(AppError::forbidden(format!(
            "registry serial {} is older than {f}",
            reg.serial
        ))
        .with_key(
            "server.error.plugin_registry_rollback",
            vars(&[
                ("serial", &reg.serial.to_string()),
                ("cached", &f.to_string()),
            ]),
        ));
    }
    Ok(reg)
}

fn sig_error() -> AppError {
    AppError::forbidden("registry signature is not valid")
        .with_key("server.error.plugin_registry_signature", Default::default())
}

/// 이 플랫폼 · 앱 버전 · 채널에서 깔 수 있는 버전. `want` 가 있으면 그 버전만.
pub fn pick<'a>(
    p: &'a RegPlugin,
    platform: &str,
    app_version: Option<&str>,
    beta: bool,
    want: Option<&str>,
) -> Option<(&'a RegVersion, &'a Asset)> {
    if p.channel == "beta" && !beta {
        return None;
    }
    p.versions
        .iter()
        .filter(|v| want.is_none_or(|w| w == v.version))
        .filter(|v| MANIFEST_VERSIONS.contains(&v.manifest_version))
        .filter(|v| {
            let min = v.min_app_version.as_deref();
            app_version.is_none_or(|app| min.is_none_or(|m| !newer(m, app)))
        })
        .filter_map(|v| {
            v.assets
                .get(platform)
                .or_else(|| v.assets.get("any"))
                .map(|a| (v, a))
        })
        .max_by(|a, b| parse_ver(&a.0.version).cmp(&parse_ver(&b.0.version)))
}

/// 지역 화된 이름: 화면 언어 → en → 아무거나 → id.
pub fn localized(m: &BTreeMap<String, String>, lang: &str, fallback: &str) -> String {
    m.get(lang)
        .or_else(|| m.get("en"))
        .or_else(|| m.values().next())
        .cloned()
        .unwrap_or_else(|| fallback.to_string())
}

/// GitHub 릴리스에서 레지스트리를 받는 곳. 시험은 주소를 픽스처 서버로 바꾼다.
#[derive(Clone)]
pub struct Remote {
    pub api: String,
    pub download: String,
    pub http: reqwest::Client,
}

impl Remote {
    pub fn github() -> Self {
        Self::new(DEFAULT_API, DEFAULT_DOWNLOAD)
    }

    pub fn new(api: &str, download: &str) -> Self {
        Self {
            api: api.trim_end_matches('/').into(),
            download: download.trim_end_matches('/').into(),
            http: tting_task_manager_server_kit::http_client(FETCH_TIMEOUT),
        }
    }

    /// 자산 주소는 `<download>/<repo>/releases/download/` 로 시작해야 한다.
    pub fn allowed(&self, repo: &str, url: &str) -> bool {
        plugin_repo_names(repo).iter().any(|repo| {
            let prefix = format!("{}/{repo}/releases/download/", self.download);
            url.starts_with(&prefix) && !url[prefix.len()..].contains("..")
        })
    }

    pub fn check_url(&self, repo: &str, url: &str) -> AppResult<()> {
        if self.allowed(repo, url) {
            Ok(())
        } else {
            Err(
                AppError::forbidden(format!("asset URL outside {repo} releases"))
                    .with_key("server.error.plugin_bad_url", Default::default()),
            )
        }
    }

    /// 맨 앞 릴리스의 `registry.json` · `.minisig`. GitHub API 는 로그인 없이 IP 마다 시간당 60번이라
    /// 한도가 없는 릴리스 주소를 먼저 쓰고, 맨 앞이 레지스트리가 아닐 때만 API 로 찾는다.
    /// 우리 저장소는 새 이름에 없으면(저장소 이름을 바꾸기 전) 옛 이름에서 받는다.
    pub async fn fetch(&self, repo: &str, token: Option<&str>) -> AppResult<Signed> {
        let mut names = plugin_repo_names(repo).into_iter();
        let first = names.next().unwrap_or_else(|| repo.to_string());
        let failed = match self.fetch_from(&first, token).await {
            Ok(signed) => return Ok(signed),
            Err(e) => e,
        };
        for name in names {
            if let Ok(signed) = self.fetch_from(&name, token).await {
                return Ok(signed);
            }
        }
        Err(failed)
    }

    async fn fetch_from(&self, repo: &str, token: Option<&str>) -> AppResult<Signed> {
        if let Some(tag) = self.latest_tag(repo).await {
            let base = format!("{}/{repo}/releases/download/{tag}", self.download);
            return self
                .signed(
                    &format!("{base}/registry.json"),
                    &format!("{base}/registry.json.minisig"),
                )
                .await;
        }
        self.fetch_listed(repo, token).await
    }

    /// `releases/latest` 가 넘겨 주는 주소 끝의 `registry-v<n>`.
    async fn latest_tag(&self, repo: &str) -> Option<String> {
        let url = format!("{}/{repo}/releases/latest", self.download);
        let res = self.http.head(url).send().await.ok()?;
        let tag = res.url().path_segments()?.next_back()?;
        let serial = tag.strip_prefix("registry-v")?;
        serial.parse::<u64>().ok()?;
        Some(tag.to_string())
    }

    /// 릴리스 목록에서 가장 큰 `registry-v<n>`.
    async fn fetch_listed(&self, repo: &str, token: Option<&str>) -> AppResult<Signed> {
        let url = format!("{}/repos/{repo}/releases?per_page=100", self.api);
        let mut req = self
            .http
            .get(&url)
            .header("accept", "application/vnd.github+json");
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        let releases: Vec<Value> = req
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(unavailable)?
            .json()
            .await
            .map_err(unavailable)?;
        let best = releases
            .iter()
            .filter_map(|r| {
                let n = r["tag_name"]
                    .as_str()?
                    .strip_prefix("registry-v")?
                    .parse::<u64>()
                    .ok()?;
                Some((n, r))
            })
            .max_by_key(|(n, _)| *n)
            .ok_or_else(|| {
                AppError::unavailable("no registry release").with_key(
                    "server.error.plugin_registry_unavailable",
                    Default::default(),
                )
            })?
            .1;
        let asset = |name: &str| -> AppResult<String> {
            best["assets"]
                .as_array()
                .and_then(|a| a.iter().find(|x| x["name"] == name))
                .and_then(|x| x["browser_download_url"].as_str())
                .map(str::to_string)
                .ok_or_else(|| {
                    AppError::unavailable(format!("registry release has no {name}")).with_key(
                        "server.error.plugin_registry_unavailable",
                        Default::default(),
                    )
                })
        };
        let (json_url, sig_url) = (asset("registry.json")?, asset("registry.json.minisig")?);
        self.check_url(repo, &json_url)?;
        self.check_url(repo, &sig_url)?;
        self.signed(&json_url, &sig_url).await
    }

    async fn signed(&self, json_url: &str, sig_url: &str) -> AppResult<Signed> {
        Ok(Signed {
            text: self.text(json_url).await?,
            signature: self.text(sig_url).await?,
        })
    }

    async fn text(&self, url: &str) -> AppResult<String> {
        self.http
            .get(url)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(unavailable)?
            .text()
            .await
            .map_err(unavailable)
    }
}

fn unavailable(e: reqwest::Error) -> AppError {
    AppError::unavailable(format!("registry download failed: {e}")).with_key(
        "server.error.plugin_registry_unavailable",
        Default::default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: &str = "VMS-Holdings/tting-task-manager-plugin";
    const BEFORE_RENAME: &str = tting_task_manager_base::legacy::PLUGIN_REPO;

    fn unzipped(bytes: &[u8]) -> String {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(bytes), &mut text).unwrap();
        text
    }

    /// 플러그인 저장소가 이름을 바꾸기 전에 서명한 실제 레지스트리. 한 글자라도 바뀌면 서명이 틀려 압축해 둔다.
    fn real() -> Signed {
        Signed {
            text: unzipped(include_bytes!("../tests/fixtures/registry-v5.json.gz")),
            signature: unzipped(include_bytes!(
                "../tests/fixtures/registry-v5.json.minisig.gz"
            )),
        }
    }

    #[test]
    fn real_registry_verifies_with_app_key() {
        let reg = verify(&real(), crate::keys::REGISTRY_PUBLIC_KEYS, OURS, None).unwrap();
        assert!(reg.serial >= 1);
        assert!(reg.plugins.iter().any(|p| p.id == "hello"));
    }

    #[test]
    fn a_registry_signed_before_the_repo_was_renamed_is_still_ours() {
        let keys = crate::keys::REGISTRY_PUBLIC_KEYS;
        let reg = verify(&real(), keys, OURS, None).unwrap();
        assert_eq!(reg.repo, BEFORE_RENAME);
        assert!(verify(&real(), keys, BEFORE_RENAME, None).is_ok());
        let asset = reg
            .plugins
            .iter()
            .flat_map(|p| &p.versions)
            .flat_map(|v| v.assets.values())
            .next()
            .unwrap();
        assert!(asset.url.contains(BEFORE_RENAME), "{}", asset.url);
        assert!(Remote::github().allowed(OURS, &asset.url));
        assert!(!Remote::github().allowed("someone/else", &asset.url));
        assert!(same_repo(OURS, OURS) && !same_repo(BEFORE_RENAME, "someone/else"));
    }

    #[test]
    fn tampered_registry_is_rejected() {
        let mut s = real();
        s.text = s.text.replacen("\"serial\"", "\"serial\" ", 1);
        let e = verify(&s, crate::keys::REGISTRY_PUBLIC_KEYS, OURS, None).unwrap_err();
        assert_eq!(e.key(), Some("server.error.plugin_registry_signature"));
    }

    #[test]
    fn rollback_and_repo_are_rejected() {
        let keys = crate::keys::REGISTRY_PUBLIC_KEYS;
        let e = verify(&real(), keys, OURS, Some(99)).unwrap_err();
        assert_eq!(e.key(), Some("server.error.plugin_registry_rollback"));
        let e = verify(&real(), keys, "someone/else", None).unwrap_err();
        assert_eq!(e.key(), Some("server.error.plugin_registry_repo"));
    }

    #[test]
    fn picks_newest_asset_for_platform() {
        let reg: Registry = serde_json::from_str(&real().text).unwrap();
        let hello = reg.plugins.iter().find(|p| p.id == "hello").unwrap();
        let (v, a) = pick(hello, "macos-arm64", Some("0.1.0"), false, None).unwrap();
        assert!(
            hello
                .versions
                .iter()
                .all(|x| !newer(&x.version, &v.version))
        );
        assert!(a.url.ends_with("-macos-arm64.tar.gz"));
        assert!(pick(hello, "beos-x64", Some("0.1.0"), false, None).is_none());
        assert!(pick(hello, "macos-arm64", Some("0.0.1"), false, None).is_none());
        assert!(pick(hello, "macos-arm64", None, false, None).is_some());
        assert!(pick(hello, "macos-arm64", Some("9.0.0"), false, Some("0.0.9")).is_none());
    }

    #[test]
    fn asset_urls_must_be_repo_releases() {
        let r = Remote::github();
        let repo = OURS;
        assert!(r.allowed(repo, "https://github.com/VMS-Holdings/tting-task-manager-plugin/releases/download/hello-v0.1.1/hello-0.1.1-macos-arm64.tar.gz"));
        assert!(!r.allowed(
            repo,
            "https://github.com/evil/tting-task-manager-plugin/releases/download/x.tar.gz"
        ));
        assert!(!r.allowed(
            repo,
            "https://example.com/VMS-Holdings/tting-task-manager-plugin/releases/download/x"
        ));
        assert!(!r.allowed(
            repo,
            "https://github.com/VMS-Holdings/tting-task-manager-plugin/releases/download/../../x"
        ));
        assert!(newer("0.10.0", "0.9.9") && !newer("0.1.0", "0.1.0"));
    }
}
