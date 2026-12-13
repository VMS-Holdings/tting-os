//! PluginService — 레지스트리 · 설치/업데이트/롤백(직렬 큐) · 권한 동의 · 활성 인스턴스 · tick · 자동 업데이트.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::{Map, Value, json};
use tokio::sync::{Mutex, RwLock};
use tting_os_base::{AppError, AppResult};
use tting_os_config::EditOp;
use tting_os_runtime::Ctx;
use tting_os_secrets::{SecretKey, SecretString};

use crate::host::{Proc, Reverse, SpawnSpec, USER_ERROR};
use crate::locale::Messages;
use crate::manifest::Manifest;
use crate::registry::{self, Asset, RegPlugin, Registry, Remote, Signed, vars};
use crate::state::{self, PluginState, States};

const CALL_TIMEOUT: Duration = Duration::from_secs(120);
const ACTIVATE_TIMEOUT: Duration = Duration::from_secs(60);
const PAGE_TIMEOUT: Duration = Duration::from_secs(30);
const REGISTRY_TTL_H: i64 = 6;
const UPDATE_EVERY_H: i64 = 24;
const NOT_CONNECTED: i64 = -32001;

struct Instance {
    manifest: Manifest,
    dir: PathBuf,
    dev: bool,
    proc: Option<Arc<Proc>>,
    methods: Vec<String>,
    tick: bool,
    page: bool,
}

struct CachedRegistry {
    reg: Arc<Registry>,
    fetched_at: DateTime<Utc>,
}

struct Staged {
    dir: PathBuf,
    manifest: Manifest,
}

pub struct PluginService {
    ctx: Arc<Ctx>,
    remote: Remote,
    keys: Vec<String>,
    platform: String,
    app_version: String,
    instances: RwLock<HashMap<String, Arc<Instance>>>,
    ops: Mutex<()>,
    registry: RwLock<Option<CachedRegistry>>,
    registry_error: std::sync::RwLock<Option<String>>,
    staged: Mutex<HashMap<String, Staged>>,
    lang: std::sync::RwLock<String>,
    me: Weak<PluginService>,
}

fn not_installed(id: &str) -> AppError {
    AppError::not_found(format!("plugin {id} is not installed"))
        .with_key("server.error.plugin_not_installed", vars(&[("id", id)]))
}

fn not_in_registry(id: &str) -> AppError {
    AppError::not_found(format!("plugin {id} is not in the registry"))
        .with_key("server.error.plugin_not_in_registry", vars(&[("id", id)]))
}

impl PluginService {
    pub fn new(ctx: Arc<Ctx>, remote: Remote, keys: Vec<String>) -> Arc<Self> {
        let lang = ctx.lang();
        Arc::new_cyclic(|me| Self {
            ctx,
            remote,
            keys,
            platform: tting_os_platform::platform_name().to_string(),
            app_version: tting_os_base::VERSION.to_string(),
            instances: RwLock::default(),
            ops: Mutex::new(()),
            registry: RwLock::default(),
            registry_error: Default::default(),
            staged: Mutex::default(),
            lang: std::sync::RwLock::new(lang),
            me: me.clone(),
        })
    }

    /// 시험용: 앱 버전 · 플랫폼을 바꾼다.
    pub fn with_target(mut self: Arc<Self>, platform: &str, app_version: &str) -> Arc<Self> {
        let s = Arc::get_mut(&mut self).expect("unshared service");
        s.platform = platform.into();
        s.app_version = app_version.into();
        self
    }

    fn repo(&self) -> String {
        self.ctx.config().plugins.repo
    }

    fn read_state(&self) -> States {
        state::read(&self.ctx.paths)
    }

    fn update_state(&self, id: &str, f: impl FnOnce(&mut PluginState)) -> AppResult<PluginState> {
        let mut s = self.read_state();
        let e = s.entry(id.to_string()).or_default();
        f(e);
        let out = e.clone();
        state::write(&self.ctx.paths, &s)?;
        Ok(out)
    }

    fn installed_dir(&self, id: &str, ver: &str) -> PathBuf {
        state::installed_dir(&self.ctx.paths, id, ver)
    }

    fn dev_dir(&self, id: &str) -> Option<(PathBuf, Manifest)> {
        state::dev_dirs().into_iter().find_map(|d| {
            let m = state::read_manifest(&d).ok()?;
            (m.id == id).then_some((d, m))
        })
    }

    fn user_skills_root(&self, id: &str) -> PathBuf {
        self.ctx.paths.user_skills_dir().join("plugins").join(id)
    }

    fn lang(&self) -> String {
        self.lang.read().expect("lang").clone()
    }

    fn page_base(&self, id: &str) -> String {
        format!(
            "http://{}:{}/plugins/{id}",
            tting_os_base::ports::HOST,
            tting_os_base::ports::env_port("TTING_OS_APP_PORT", self.ctx.config().ports.app)
        )
    }

    // ── 레지스트리 ──

    async fn cache_load(&self, repo: &str) -> Option<Signed> {
        let pool = self.ctx.app().ok()?;
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT body, signature FROM plugin_registry_cache WHERE repo = $1")
                .bind(repo)
                .fetch_optional(pool)
                .await
                .ok()?;
        row.map(|(text, signature)| Signed { text, signature })
    }

    async fn cache_store(&self, repo: &str, serial: u64, s: &Signed) {
        let Ok(pool) = self.ctx.app() else { return };
        let r = sqlx::query(
            "INSERT INTO plugin_registry_cache (repo, serial, body, signature, fetched_at)
             VALUES ($1, $2, $3, $4, now())
             ON CONFLICT (repo) DO UPDATE SET serial = EXCLUDED.serial, body = EXCLUDED.body,
               signature = EXCLUDED.signature, fetched_at = now()",
        )
        .bind(repo)
        .bind(serial as i64)
        .bind(&s.text)
        .bind(&s.signature)
        .execute(pool)
        .await;
        if let Err(e) = r {
            tracing::warn!(error = %e, "plugin registry cache write failed");
        }
    }

    async fn github_token(&self) -> Option<String> {
        let r = self.ctx.config().plugins.github_token_secret_ref?;
        let key = SecretKey::parse(&r).ok()?;
        let v = self.ctx.secrets.get(&key).await.ok()??;
        Some(v.expose().to_string())
    }

    fn keys(&self) -> Vec<&str> {
        self.keys.iter().map(String::as_str).collect()
    }

    /// 마지막 레지스트리 오류 (doctor 가 본다).
    pub fn registry_error(&self) -> Option<String> {
        self.registry_error.read().expect("err").clone()
    }

    /// 검증된 레지스트리. 6시간 캐시. 받기 · 검증이 실패하면 이전 캐시를 쓴다 (04 §4-3 ②).
    pub async fn registry(&self, refresh: bool) -> AppResult<Arc<Registry>> {
        let repo = self.repo();
        if self.registry.read().await.is_none()
            && let Some(s) = self.cache_load(&repo).await
            && let Ok(reg) = registry::verify(&s, &self.keys(), &repo, None)
        {
            *self.registry.write().await = Some(CachedRegistry {
                reg: Arc::new(reg),
                fetched_at: DateTime::<Utc>::MIN_UTC,
            });
        }
        if !refresh
            && let Some(c) = self.registry.read().await.as_ref()
            && Utc::now() - c.fetched_at < chrono::Duration::hours(REGISTRY_TTL_H)
            && c.reg.repo.eq_ignore_ascii_case(&repo)
        {
            return Ok(c.reg.clone());
        }
        let floor = self
            .registry
            .read()
            .await
            .as_ref()
            .filter(|c| c.reg.repo.eq_ignore_ascii_case(&repo))
            .map(|c| c.reg.serial);
        let token = self.github_token().await;
        let fetched = async {
            let s = self.remote.fetch(&repo, token.as_deref()).await?;
            let reg = registry::verify(&s, &self.keys(), &repo, floor)?;
            Ok::<_, AppError>((s, reg))
        }
        .await;
        match fetched {
            Ok((s, reg)) => {
                self.cache_store(&repo, reg.serial, &s).await;
                let reg = Arc::new(reg);
                *self.registry.write().await = Some(CachedRegistry {
                    reg: reg.clone(),
                    fetched_at: Utc::now(),
                });
                *self.registry_error.write().expect("err") = None;
                self.apply_delisted(&reg).await;
                Ok(reg)
            }
            Err(e) => {
                tracing::warn!(error = %e, "plugin registry refresh failed");
                *self.registry_error.write().expect("err") = Some(e.to_string());
                match self.registry.read().await.as_ref() {
                    Some(c) if c.reg.repo.eq_ignore_ascii_case(&repo) => Ok(c.reg.clone()),
                    _ => Err(e),
                }
            }
        }
    }

    /// 설치된 플러그인이 레지스트리에서 빠졌으면 표시하고, 사유가 `security` 면 끈다 (04 §4-4).
    async fn apply_delisted(&self, reg: &Registry) {
        for (id, st) in self.read_state() {
            let reason = reg
                .delisted
                .iter()
                .find(|d| d.id == id)
                .map(|d| d.reason.clone())
                .or_else(|| {
                    (!reg.plugins.iter().any(|p| p.id == id)).then(|| "missing".to_string())
                });
            if reason == st.delisted {
                continue;
            }
            let security = reason.as_deref() == Some("security");
            if security {
                self.deactivate(&id).await;
                self.ctx.events.emit(
                    "notice",
                    json!({"key": "plugins.notice_security_off", "vars": {"id": id}, "level": "error", "route": {"screen": "plugins", "key": id}}),
                );
            }
            let _ = self.update_state(&id, |s| {
                s.delisted = reason.clone();
                if security {
                    s.enabled = false;
                }
            });
        }
        self.ctx.events.emit("changed", json!({"scope": "plugins"}));
    }

    fn beta(&self) -> bool {
        self.ctx.config().plugins.channel == "beta"
    }

    fn find<'a>(&self, reg: &'a Registry, id: &str) -> AppResult<&'a RegPlugin> {
        if reg.delisted.iter().any(|d| d.id == id) {
            return Err(AppError::forbidden(format!("plugin {id} is delisted"))
                .with_key("server.error.plugin_delisted", vars(&[("id", id)])));
        }
        reg.plugins
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| not_in_registry(id))
    }

    fn pick<'a>(
        &self,
        p: &'a RegPlugin,
        want: Option<&str>,
    ) -> AppResult<(&'a registry::RegVersion, &'a Asset)> {
        registry::pick(p, &self.platform, &self.app_version, self.beta(), want).ok_or_else(|| {
            AppError::not_found(format!("{} has no build for {}", p.id, self.platform)).with_key(
                "server.error.plugin_no_asset",
                vars(&[("id", &p.id), ("platform", &self.platform)]),
            )
        })
    }

    /// 레지스트리 카탈로그 + 설치 상태 (`plugins.catalog`).
    pub async fn catalog(&self, refresh: bool) -> AppResult<Value> {
        let lang = self.lang();
        let st = self.read_state();
        let reg = match self.registry(refresh).await {
            Ok(r) => r,
            Err(e) => {
                return Ok(json!({
                    "items": [], "delisted": [],
                    "registry": { "repo": self.repo(), "error": e.body() },
                }));
            }
        };
        let fetched_at = self.registry.read().await.as_ref().map(|c| c.fetched_at);
        let items: Vec<Value> = reg
            .plugins
            .iter()
            .filter(|p| p.channel != "beta" || self.beta())
            .map(|p| {
                let best = registry::pick(p, &self.platform, &self.app_version, self.beta(), None);
                let platforms: Vec<&String> = p
                    .versions
                    .iter()
                    .max_by(|a, b| {
                        if registry::newer(&a.version, &b.version) {
                            std::cmp::Ordering::Greater
                        } else {
                            std::cmp::Ordering::Less
                        }
                    })
                    .map(|v| v.assets.keys().collect())
                    .unwrap_or_default();
                json!({
                    "id": p.id,
                    "name": registry::localized(&p.name, &lang, &p.id),
                    "description": registry::localized(&p.description, &lang, ""),
                    "category": p.category.clone().unwrap_or_else(|| "other".into()),
                    "publisher": p.publisher,
                    "channel": p.channel,
                    "latest": best.map(|(v, _)| v.version.clone()),
                    "size": best.map(|(_, a)| a.size),
                    "available": best.is_some(),
                    "platforms": platforms,
                    "installed": st.get(&p.id).and_then(|s| s.version.clone()),
                })
            })
            .collect();
        Ok(json!({
            "items": items,
            "delisted": reg.delisted,
            "registry": {
                "repo": reg.repo, "serial": reg.serial, "generated_at": reg.generated_at,
                "fetched_at": fetched_at.filter(|t| *t != DateTime::<Utc>::MIN_UTC),
                "stale": self.registry_error(),
                "platform": self.platform,
            },
        }))
    }

    // ── 설치 · 업데이트 ──

    async fn stage(&self, id: &str, ver: &str, asset: &Asset) -> AppResult<Manifest> {
        let key = format!("{id}@{ver}");
        if let Some(s) = self.staged.lock().await.get(&key)
            && s.dir.is_dir()
        {
            return Ok(s.manifest.clone());
        }
        self.remote.check_url(&self.repo(), &asset.url)?;
        let body = crate::bundle::download(&self.remote.http, id, asset).await?;
        let dir = self
            .ctx
            .paths
            .plugins_dir()
            .join(".staging")
            .join(format!("{id}-{ver}-{}", ulid::Ulid::new()));
        crate::bundle::unpack(id, &body, &dir)?;
        let checked = state::read_manifest(&dir).and_then(|m| {
            let bad = |why: String| {
                AppError::invalid(why.clone()).with_key(
                    "server.error.plugin_bundle_invalid",
                    vars(&[("id", id), ("reason", &why)]),
                )
            };
            if m.id != id || m.version != ver {
                return Err(bad(format!("bundle is {}@{}", m.id, m.version)));
            }
            if !m.supports(&self.platform) {
                return Err(bad(format!("no support for {}", self.platform)));
            }
            if let Some(s) = &m.server
                && !tting_os_platform::plugin_bin(&dir, &s.bin).is_file()
            {
                return Err(bad(format!("{} is missing", s.bin)));
            }
            Ok(m)
        });
        match checked {
            Ok(m) => {
                self.staged.lock().await.insert(
                    key,
                    Staged {
                        dir,
                        manifest: m.clone(),
                    },
                );
                Ok(m)
            }
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                Err(e)
            }
        }
    }

    async fn commit_staged(&self, id: &str, ver: &str) -> AppResult<PathBuf> {
        let s = self
            .staged
            .lock()
            .await
            .remove(&format!("{id}@{ver}"))
            .ok_or_else(|| not_in_registry(id))?;
        let fin = self.installed_dir(id, ver);
        if fin.exists() {
            std::fs::remove_dir_all(&fin).map_err(AppError::internal)?;
        }
        if let Some(p) = fin.parent() {
            std::fs::create_dir_all(p).map_err(AppError::internal)?;
        }
        std::fs::rename(&s.dir, &fin).map_err(AppError::internal)?;
        Ok(fin)
    }

    fn consent_payload(&self, m: &Manifest, digest: &str) -> Value {
        let msgs = Messages::load(
            &self.staged_dir_for(&m.id, &m.version).unwrap_or_default(),
            &self.lang(),
        );
        json!({
            "status": "consent_required",
            "id": m.id, "version": m.version,
            "name": msgs.text(&m.name),
            "permissions": m.permissions, "requires": m.requires,
            "consent": digest,
        })
    }

    fn staged_dir_for(&self, id: &str, ver: &str) -> Option<PathBuf> {
        self.staged
            .try_lock()
            .ok()?
            .get(&format!("{id}@{ver}"))
            .map(|s| s.dir.clone())
    }

    fn guard_installable(&self, id: &str) -> AppResult<()> {
        if id == crate::BUILTIN_ID {
            return Err(AppError::forbidden("built-in plugin")
                .with_key("server.error.plugin_builtin", vars(&[("id", id)])));
        }
        if self.dev_dir(id).is_some() {
            return Err(
                AppError::conflict(format!("{id} runs from TTING_OS_PLUGIN_DEV"))
                    .with_key("server.error.plugin_dev", vars(&[("id", id)])),
            );
        }
        Ok(())
    }

    /// 설치. 권한 동의(`consent`)가 지문과 다르면 설치하지 않고 동의할 내용을 돌려준다.
    pub async fn install(
        &self,
        id: &str,
        version: Option<&str>,
        consent: Option<&str>,
    ) -> AppResult<Value> {
        self.guard_installable(id)?;
        let reg = self.registry(false).await?;
        let p = self.find(&reg, id)?;
        let (v, asset) = self.pick(p, version)?;
        let m = self.stage(id, &v.version, asset).await?;
        let digest = m.consent_digest();
        if consent != Some(digest.as_str()) {
            return Ok(self.consent_payload(&m, &digest));
        }
        let _g = self.ops.lock().await;
        self.commit_staged(id, &v.version).await?;
        self.switch_to(id, &v.version, &digest).await
    }

    pub async fn update(&self, id: &str, consent: Option<&str>) -> AppResult<Value> {
        self.guard_installable(id)?;
        let st = self
            .read_state()
            .get(id)
            .cloned()
            .ok_or_else(|| not_installed(id))?;
        let reg = self.registry(true).await?;
        let p = self.find(&reg, id)?;
        let (v, asset) = self.pick(p, None)?;
        self.update_state(id, |s| {
            s.latest = Some(v.version.clone());
            s.checked_at = Some(Utc::now());
        })?;
        if st
            .version
            .as_deref()
            .is_some_and(|cur| !registry::newer(&v.version, cur))
        {
            return Ok(json!({"status": "current", "id": id, "version": st.version}));
        }
        let m = self.stage(id, &v.version, asset).await?;
        let digest = m.consent_digest();
        if st.granted.as_deref() != Some(digest.as_str()) && consent != Some(digest.as_str()) {
            self.update_state(id, |s| s.needs_consent = Some(v.version.clone()))?;
            return Ok(self.consent_payload(&m, &digest));
        }
        let _g = self.ops.lock().await;
        self.commit_staged(id, &v.version).await?;
        self.switch_to(id, &v.version, &digest).await
    }

    /// 새 버전을 켠다. 활성화가 실패하면 직전 버전으로 되돌린다 (b02 §8).
    async fn switch_to(&self, id: &str, ver: &str, granted: &str) -> AppResult<Value> {
        let prev = self.read_state().get(id).and_then(|s| s.version.clone());
        let dir = self.installed_dir(id, ver);
        self.deactivate(id).await;
        match self.activate(&dir, false).await {
            Ok(inst) => {
                self.instances.write().await.insert(id.to_string(), inst);
                let changed = prev.as_deref() != Some(ver);
                self.update_state(id, |s| {
                    if changed {
                        s.previous = prev.clone();
                    }
                    s.version = Some(ver.to_string());
                    s.latest = Some(ver.to_string());
                    s.enabled = true;
                    s.error = None;
                    s.needs_consent = None;
                    s.granted = Some(granted.to_string());
                    s.checked_at = Some(Utc::now());
                    if prev.is_none() {
                        s.auto_update = self.ctx.config().plugins.auto_update;
                    }
                })?;
                self.prune_versions(id, &[Some(ver.to_string()), prev.clone()]);
                self.ctx.events.emit("changed", json!({"scope": "plugins"}));
                Ok(json!({"status": "installed", "id": id, "version": ver}))
            }
            Err(e) => {
                let msg = e.to_string();
                if prev.as_deref() != Some(ver) {
                    let _ = std::fs::remove_dir_all(&dir);
                }
                match &prev {
                    Some(p) => {
                        if let Err(e2) = self.start(&self.installed_dir(id, p), false).await {
                            tracing::warn!(plugin = id, error = %e2, "rollback restart failed");
                        }
                        self.update_state(id, |s| {
                            s.error = Some(format!("{ver} failed to start, kept {p}: {msg}"))
                        })?;
                    }
                    None => {
                        let mut s = self.read_state();
                        s.remove(id);
                        state::write(&self.ctx.paths, &s)?;
                    }
                }
                self.ctx.events.emit(
                    "notice",
                    json!({"key": "plugins.notice_activate_failed", "vars": {"id": id, "version": ver}, "level": "error", "route": {"screen": "plugins", "key": id}}),
                );
                Err(e)
            }
        }
    }

    fn prune_versions(&self, id: &str, keep: &[Option<String>]) {
        let Ok(rd) = std::fs::read_dir(self.ctx.paths.plugins_dir().join(id)) else {
            return;
        };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !keep.iter().flatten().any(|k| *k == n) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }

    pub async fn remove(&self, id: &str) -> AppResult<Value> {
        self.guard_installable(id)?;
        let _g = self.ops.lock().await;
        if !self.read_state().contains_key(id) {
            return Err(not_installed(id));
        }
        self.deactivate(id).await;
        let dir = self.ctx.paths.plugins_dir().join(id);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(AppError::internal)?;
        }
        let mut s = self.read_state();
        s.remove(id);
        state::write(&self.ctx.paths, &s)?;
        if let Ok(keys) = self.ctx.secrets.list(&format!("plugins/{id}/")).await {
            for k in keys {
                let _ = self.ctx.secrets.delete(&k).await;
            }
        }
        self.ctx.events.emit("changed", json!({"scope": "plugins"}));
        Ok(json!({"id": id, "removed": true}))
    }

    pub async fn toggle(&self, id: &str, enabled: bool) -> AppResult<Value> {
        let _g = self.ops.lock().await;
        if let Some((dir, _)) = self.dev_dir(id) {
            if enabled {
                self.start(&dir, true).await?
            } else {
                self.deactivate(id).await
            }
            return Ok(json!({"id": id, "enabled": enabled, "dev": true}));
        }
        let st = self
            .read_state()
            .get(id)
            .cloned()
            .ok_or_else(|| not_installed(id))?;
        if enabled {
            if st.delisted.as_deref() == Some("security") {
                return Err(AppError::forbidden(format!("plugin {id} is delisted"))
                    .with_key("server.error.plugin_delisted", vars(&[("id", id)])));
            }
            let ver = st.version.clone().ok_or_else(|| not_installed(id))?;
            let r = self.start(&self.installed_dir(id, &ver), false).await;
            self.update_state(id, |s| {
                s.enabled = true;
                s.error = r.as_ref().err().map(|e| e.to_string());
            })?;
            r?;
        } else {
            self.deactivate(id).await;
            self.update_state(id, |s| s.enabled = false)?;
        }
        self.ctx.events.emit("changed", json!({"scope": "plugins"}));
        Ok(json!({"id": id, "enabled": enabled}))
    }

    pub fn set_auto_update(&self, id: &str, on: bool) -> AppResult<Value> {
        if !self.read_state().contains_key(id) {
            return Err(not_installed(id));
        }
        self.update_state(id, |s| s.auto_update = on)?;
        Ok(json!({"id": id, "auto_update": on}))
    }

    /// 24시간마다: 동의한 권한 그대로인 새 버전만 받는다. 권한이 늘었으면 멈추고 알린다.
    pub async fn auto_update_due(&self) {
        if !self.ctx.config().plugins.auto_update {
            return;
        }
        let now = Utc::now();
        for (id, st) in self.read_state() {
            if !st.auto_update
                || !st.enabled
                || st.delisted.is_some()
                || self.dev_dir(&id).is_some()
                || st
                    .checked_at
                    .is_some_and(|t| now - t < chrono::Duration::hours(UPDATE_EVERY_H))
            {
                continue;
            }
            match self.update(&id, None).await {
                Ok(v) if v["status"] == "consent_required" => {
                    self.ctx.events.emit(
                        "notice",
                        json!({"key": "plugins.notice_needs_consent", "vars": {"id": id, "version": v["version"]}, "level": "warn", "route": {"screen": "plugins", "key": id}}),
                    );
                }
                Ok(_) => {}
                Err(e) => {
                    tracing::warn!(plugin = %id, error = %e, "plugin auto update failed");
                    let _ = self.update_state(&id, |s| s.checked_at = Some(now));
                }
            }
        }
    }

    // ── 실행 ──

    pub fn values(&self, m: &Manifest) -> Map<String, Value> {
        let mut out = m.defaults();
        let cfg = tting_os_config::load(&self.ctx.paths).unwrap_or_else(|_| self.ctx.config());
        if let Some(Ok(Value::Object(o))) =
            cfg.plugins.sections.get(&m.id).map(serde_json::to_value)
        {
            for (k, v) in o {
                if m.setting(&k).is_some_and(|s| s["type"] != "secret") || k == "skills" {
                    out.insert(k, v);
                }
            }
        }
        out
    }

    fn vaults(&self, m: &Manifest) -> Map<String, Value> {
        if m.vault_access().is_none() {
            return Map::new();
        }
        self.ctx
            .config()
            .vaults
            .keys()
            .map(|k| (k.clone(), json!(self.ctx.paths.vault_dir(k))))
            .collect()
    }

    fn host_object(&self, m: &Manifest, dir: &Path) -> Value {
        let cfg = self.ctx.config();
        let values = self.values(m);
        let overrides = values
            .get("skills")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        let skill_dirs = crate::skills::resolve(
            &dir.join("skills"),
            &self.user_skills_root(&m.id),
            &overrides,
        );
        json!({
            "id": m.id, "version": m.version,
            "dir": dir, "data_dir": self.ctx.paths.plugin_data_dir(&m.id),
            "skills_dir": self.user_skills_root(&m.id),
            "skill_dirs": skill_dirs,
            "page_base_url": self.page_base(&m.id),
            "config": values,
            "vaults": self.vaults(m),
            "vault_access": m.vault_access(),
            "models": models(&cfg),
            "lang": self.lang(),
            "platform": self.platform,
            "paths_sep": tting_os_platform::PATH_SEPARATOR,
        })
    }

    async fn activate(&self, dir: &Path, dev: bool) -> AppResult<Arc<Instance>> {
        let m = state::read_manifest(dir)?;
        let data = self.ctx.paths.plugin_data_dir(&m.id);
        std::fs::create_dir_all(&data).map_err(AppError::internal)?;
        if let Err(e) =
            crate::skills::sync_copies(&dir.join("skills"), &self.user_skills_root(&m.id))
        {
            tracing::warn!(plugin = %m.id, error = %e, "skill copy sync failed");
        }
        let Some(server) = m.server.clone() else {
            return Ok(Arc::new(Instance {
                manifest: m,
                dir: dir.to_path_buf(),
                dev,
                proc: None,
                methods: vec![],
                tick: false,
                page: false,
            }));
        };
        let spec = SpawnSpec {
            program: tting_os_platform::plugin_bin(dir, &server.bin),
            args: server.args.clone(),
            cwd: dir.to_path_buf(),
            env: plugin_env(&self.ctx.paths, &m, dir, &self.lang()),
            log: self
                .ctx
                .paths
                .logs_dir()
                .join(format!("plugin-{}.log", m.id)),
        };
        let proc = Proc::spawn(&m.id, spec, self.reverse(m.clone()))?;
        let host = self.host_object(&m, dir);
        let r = match proc
            .request("activate", json!({"host": host}), ACTIVATE_TIMEOUT)
            .await
        {
            Ok(r) => r,
            Err(e) => {
                proc.shutdown().await;
                return Err(
                    AppError::unavailable(format!("{} activate: {e}", m.id)).with_key(
                        "server.error.plugin_activate_failed",
                        vars(&[("id", &m.id), ("version", &m.version)]),
                    ),
                );
            }
        };
        let methods = r["methods"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        Ok(Arc::new(Instance {
            manifest: m,
            dir: dir.to_path_buf(),
            dev,
            proc: Some(proc),
            methods,
            tick: r["tick"].as_bool().unwrap_or(false),
            page: r["page"].as_bool().unwrap_or(false),
        }))
    }

    async fn deactivate(&self, id: &str) {
        let inst = self.instances.write().await.remove(id);
        if let Some(i) = inst
            && let Some(p) = &i.proc
        {
            p.shutdown().await;
        }
    }

    async fn start(&self, dir: &Path, dev: bool) -> AppResult<()> {
        let inst = self.activate(dir, dev).await?;
        let id = inst.manifest.id.clone();
        self.deactivate(&id).await;
        self.instances.write().await.insert(id, inst);
        Ok(())
    }

    /// 서버 기동 시: 개발 폴더 + 켜진 설치본.
    pub async fn load_all(&self) {
        let _ = std::fs::remove_dir_all(self.ctx.paths.plugins_dir().join(".staging"));
        let mut dev_ids = Vec::new();
        for d in state::dev_dirs() {
            match self.start(&d, true).await {
                Ok(()) => {
                    if let Ok(m) = state::read_manifest(&d) {
                        dev_ids.push(m.id);
                    }
                }
                Err(e) => tracing::warn!(dir = %d.display(), error = %e, "dev plugin failed"),
            }
        }
        for (id, st) in self.read_state() {
            if dev_ids.contains(&id) || !st.enabled {
                continue;
            }
            let Some(ver) = st.version.clone() else {
                continue;
            };
            let r = self.start(&self.installed_dir(&id, &ver), false).await;
            let _ = self.update_state(&id, |s| s.error = r.err().map(|e| e.to_string()));
        }
    }

    async fn instance(&self, id: &str) -> Option<Arc<Instance>> {
        self.instances.read().await.get(id).cloned()
    }

    pub async fn shutdown_all(&self) {
        let ids: Vec<String> = self.instances.read().await.keys().cloned().collect();
        for id in ids {
            self.deactivate(&id).await;
        }
    }

    fn reverse(&self, m: Manifest) -> Reverse {
        let me = self.me.clone();
        Arc::new(move |method: String, params: Value| {
            let me = me.clone();
            let m = m.clone();
            Box::pin(async move {
                let Some(svc) = me.upgrade() else {
                    return Err((-32603, "host is shutting down".into()));
                };
                svc.handle_reverse(&m, &method, params).await
            })
        })
    }

    async fn handle_reverse(
        &self,
        m: &Manifest,
        method: &str,
        p: Value,
    ) -> Result<Value, (i64, String)> {
        let user = |e: AppError| (USER_ERROR, e.to_string());
        let forbidden = |what: String| Err((USER_ERROR, format!("forbidden: {what}")));
        match method {
            "host.config" => Ok(Value::Object(self.values(m))),
            "host.models" => Ok(models(&self.ctx.config())),
            "host.model_json" => {
                let cfg = self.ctx.config();
                let model = match (p["model"].as_str(), p["role"].as_str()) {
                    (Some(x), _) if !x.is_empty() => x.to_string(),
                    (_, Some("batch")) => cfg.models.batch.clone(),
                    (_, Some("conversation")) => cfg.models.conversation.clone(),
                    _ => cfg.models.judge.clone(),
                };
                let schema = p
                    .get("schema")
                    .cloned()
                    .unwrap_or(json!({"type": "object"}));
                let out = tting_os_model::run_json(tting_os_model::ModelCall {
                    model: &model,
                    system: p["system"].as_str().unwrap_or(""),
                    input: p["input"].as_str().unwrap_or(""),
                    schema: &schema,
                    timeout: Duration::from_secs(
                        p["timeout_s"].as_u64().unwrap_or(180).clamp(5, 1800),
                    ),
                })
                .await
                .map_err(user)?;
                Ok(json!({"value": out.value, "cost_usd": out.cost_usd}))
            }
            "host.run" => {
                let cmd = p["cmd"].as_str().unwrap_or("");
                if !m.permissions.run.iter().any(|r| r == cmd) || is_script_launcher(cmd) {
                    return forbidden(format!("host.run {cmd} is not in permissions.run"));
                }
                host_run(&p).await.map_err(user)
            }
            "host.say" => {
                tracing::info!(
                    "[plugin:{}] {}: {}",
                    m.id,
                    p["target"].as_str().unwrap_or(""),
                    tting_os_scrub::scrubbed_line(p["message"].as_str().unwrap_or(""), 2000)
                );
                Ok(Value::Null)
            }
            "host.notify" => {
                let dir = self.instance(&m.id).await.map(|i| i.dir.clone());
                let msgs = Messages::load(&dir.unwrap_or_default(), &self.lang());
                let key = p["key"].as_str().unwrap_or("");
                let empty = Map::new();
                let text: String = msgs
                    .format(key, p["vars"].as_object().unwrap_or(&empty))
                    .chars()
                    .take(300)
                    .collect();
                let level = p["level"]
                    .as_str()
                    .filter(|l| ["info", "ok", "warn", "error"].contains(l))
                    .unwrap_or("info");
                self.ctx.events.emit(
                    "notice",
                    json!({"key": "plugins.notice", "vars": {"plugin": msgs.text(&m.name), "text": tting_os_scrub::scrub(&text)}, "level": level, "route": {"screen": "plugin", "key": m.id}}),
                );
                Ok(Value::Null)
            }
            "host.plugins.call" => {
                let id = p["id"].as_str().unwrap_or("").to_string();
                if id == m.id || !m.requires.plugins.iter().any(|r| r["id"] == id.as_str()) {
                    return forbidden(format!("{id} is not in requires.plugins"));
                }
                let method = p["method"].as_str().unwrap_or("").to_string();
                Box::pin(self.call(&id, &method, p.get("args").cloned().unwrap_or(json!({}))))
                    .await
                    .map_err(user)
            }
            "host.secret" => {
                let key = p["key"].as_str().unwrap_or("");
                if !m.secret_keys().iter().any(|k| k == key) {
                    return forbidden(format!("secret {key} is not declared"));
                }
                let k = SecretKey::parse(&format!("plugins/{}/{key}", m.id)).map_err(user)?;
                let v = self.ctx.secrets.get(&k).await.map_err(user)?;
                Ok(json!({"value": v.as_ref().map(SecretString::expose)}))
            }
            "host.t" => {
                let key = p["key"].as_str().unwrap_or("");
                let v: tting_os_i18n::Vars = p["vars"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .collect();
                Ok(json!({"text": self.ctx.i18n.t(&self.lang(), key, &v)}))
            }
            "host.oauth_token" => {
                let provider = p["provider"].as_str().unwrap_or("");
                if !m.requires.mcp.iter().any(|r| r["provider"] == provider) {
                    return forbidden(format!("{provider} is not in requires.mcp"));
                }
                let account = self.ctx.account_for_source(provider);
                match account {
                    Some(a) => match tting_os_accounts::access_token(&self.ctx, &a, None).await {
                        Ok(t) => Ok(json!({"access_token": t})),
                        Err(_) => Err((NOT_CONNECTED, "not_connected".into())),
                    },
                    None => Err((NOT_CONNECTED, "not_connected".into())),
                }
            }
            _ => Err((-32601, format!("method not found: {method}"))),
        }
    }

    pub async fn call(&self, id: &str, method: &str, args: Value) -> AppResult<Value> {
        let inst = self.instance(id).await.ok_or_else(|| {
            AppError::not_found(format!("plugin {id} is not running"))
                .with_key("server.error.plugin_not_running", vars(&[("id", id)]))
        })?;
        let unknown = || {
            AppError::not_found(format!("{id}.{method}")).with_key(
                "server.error.plugin_method_unknown",
                vars(&[("id", id), ("method", method)]),
            )
        };
        if !inst.methods.iter().any(|x| x == method) {
            return Err(unknown());
        }
        let proc = inst.proc.as_ref().ok_or_else(unknown)?;
        proc.request(
            "call",
            json!({"method": method, "args": args}),
            CALL_TIMEOUT,
        )
        .await
    }

    pub async fn page(
        &self,
        id: &str,
        path: &str,
        method: &str,
        range: Option<&str>,
    ) -> AppResult<Option<Value>> {
        let Some(inst) = self.instance(id).await else {
            return Ok(None);
        };
        let (Some(proc), true) = (inst.proc.as_ref(), inst.page) else {
            return Ok(None);
        };
        let v = proc
            .request(
                "page",
                json!({"path": path, "method": method, "range": range}),
                PAGE_TIMEOUT,
            )
            .await?;
        Ok((!v.is_null()).then_some(v))
    }

    pub async fn ui_root(&self, id: &str) -> AppResult<Value> {
        let inst = self.instance(id).await.ok_or_else(|| {
            AppError::not_found(format!("plugin {id} is not running"))
                .with_key("server.error.plugin_not_running", vars(&[("id", id)]))
        })?;
        let ui = inst.manifest.ui.as_deref().ok_or_else(|| {
            AppError::not_found(format!("{id} has no screen"))
                .with_key("server.error.plugin_no_ui", vars(&[("id", id)]))
        })?;
        let entry = Path::new(ui);
        let root = inst.dir.join(entry.parent().unwrap_or(Path::new("")));
        Ok(json!({
            "root": root,
            "entry": entry.file_name().map(|f| f.to_string_lossy().to_string()),
            "version": inst.manifest.version, "dev": inst.dev,
        }))
    }

    /// 플러그인 화면 `init` 에 싣는 것 (b02 §6-2): 문구 · 언어 · 진입 파일.
    pub async fn frame(&self, id: &str) -> AppResult<Value> {
        let root = self.ui_root(id).await?;
        let inst = self.instance(id).await.ok_or_else(|| not_installed(id))?;
        let lang = self.lang();
        let msgs = Messages::load(&inst.dir, &lang);
        Ok(json!({
            "id": id, "name": msgs.text(&inst.manifest.name),
            "entry": root["entry"], "version": root["version"], "dev": root["dev"],
            "lang": lang, "dir": "ltr", "locale_messages": msgs.raw(),
        }))
    }

    pub async fn tick_all(&self) {
        self.sync_lang().await;
        let list: Vec<Arc<Instance>> = self.instances.read().await.values().cloned().collect();
        let now = Utc::now().to_rfc3339();
        for i in list.into_iter().filter(|i| i.tick) {
            if let Some(p) = &i.proc
                && let Err(e) = p
                    .request("tick", json!({"now": now}), Duration::from_secs(50))
                    .await
            {
                tracing::warn!(plugin = %i.manifest.id, error = %e, "plugin tick failed");
            }
        }
    }

    /// 화면 언어가 바뀌었으면 켜진 플러그인에 `lang_changed` (04 §5).
    pub async fn sync_lang(&self) {
        let now = self.ctx.lang();
        if now == self.lang() {
            return;
        }
        *self.lang.write().expect("lang") = now.clone();
        let list: Vec<Arc<Instance>> = self.instances.read().await.values().cloned().collect();
        for i in list {
            if let Some(p) = &i.proc {
                let _ = p
                    .request(
                        "lang_changed",
                        json!({"lang": now}),
                        Duration::from_secs(10),
                    )
                    .await;
            }
        }
    }

    // ── 설정 · 비밀 ──

    async fn manifest_of(&self, id: &str) -> AppResult<Manifest> {
        if let Some(i) = self.instance(id).await {
            return Ok(i.manifest.clone());
        }
        state::current_dir(&self.ctx.paths, id)
            .map(|(_, m, _)| m)
            .ok_or_else(|| not_installed(id))
    }

    pub async fn configure(
        &self,
        id: &str,
        key: &str,
        value: Value,
        revision: Option<&str>,
    ) -> AppResult<Value> {
        let m = self.manifest_of(id).await?;
        let setting = m.setting(key).ok_or_else(|| {
            AppError::invalid(format!("{id} has no setting {key}"))
                .with_key("server.error.plugin_setting_unknown", vars(&[("key", key)]))
        })?;
        if setting["type"] == "secret" {
            return Err(AppError::invalid(format!("{key} is a secret")).with_key(
                "server.error.plugin_secret_via_configure",
                vars(&[("key", key)]),
            ));
        }
        let op = if value.is_null() {
            EditOp::delete(&["plugins", id, key])
        } else {
            crate::manifest::check_value(setting, &value).map_err(|e| {
                AppError::invalid(format!("{key}: {e}")).with_key(
                    "server.error.plugin_setting_invalid",
                    vars(&[("key", key), ("reason", &e)]),
                )
            })?;
            if setting["type"] == "vault"
                && let Some(v) = value.as_str().filter(|v| !v.is_empty())
                && !self.ctx.config().vaults.contains_key(v)
            {
                return Err(AppError::invalid(format!("no vault {v}"))
                    .with_key("server.error.vault_not_found", vars(&[("name", v)])));
            }
            let y: serde_yaml::Value = serde_yaml::to_value(&value).map_err(AppError::internal)?;
            EditOp::Set {
                path: vec!["plugins".into(), id.to_string(), key.to_string()],
                value: y,
            }
        };
        let rev = tting_os_config::edit_config_file(&self.ctx.paths, revision, &[op])?;
        self.ctx.reload_config()?;
        let values = self.values(&m);
        if let Some(p) = self.instance(id).await.and_then(|i| i.proc.clone())
            && let Err(e) = p
                .request(
                    "config_changed",
                    json!({"config": values}),
                    Duration::from_secs(10),
                )
                .await
        {
            tracing::warn!(plugin = id, error = %e, "config_changed failed");
        }
        Ok(json!({"id": id, "values": values, "revision": rev}))
    }

    async fn secret_key(&self, id: &str, key: &str) -> AppResult<SecretKey> {
        let m = self.manifest_of(id).await?;
        if !m.secret_keys().iter().any(|k| k == key) {
            return Err(AppError::invalid(format!("{id} has no secret {key}"))
                .with_key("server.error.plugin_setting_unknown", vars(&[("key", key)])));
        }
        SecretKey::parse(&format!("plugins/{id}/{key}"))
    }

    pub async fn set_secret(&self, id: &str, key: &str, value: SecretString) -> AppResult<Value> {
        let k = self.secret_key(id, key).await?;
        self.ctx.secrets.set(&k, value).await?;
        self.ctx.events.emit("changed", json!({"scope": "plugins"}));
        Ok(json!({"id": id, "key": key, "set": true}))
    }

    pub async fn delete_secret(&self, id: &str, key: &str) -> AppResult<Value> {
        let k = self.secret_key(id, key).await?;
        self.ctx.secrets.delete(&k).await?;
        self.ctx.events.emit("changed", json!({"scope": "plugins"}));
        Ok(json!({"id": id, "key": key, "set": false}))
    }

    pub async fn mcp_command(&self, id: &str, client: &str) -> AppResult<Value> {
        let m = self.manifest_of(id).await?;
        let mcp = m.mcp.as_ref().ok_or_else(|| {
            AppError::not_found(format!("{id} has no MCP server"))
                .with_key("server.error.plugin_no_mcp", vars(&[("id", id)]))
        })?;
        Ok(json!({"command": mcp_command(client, &mcp.name, id)?}))
    }

    pub async fn vault_users(&self, vault: &str) -> Vec<String> {
        let mut out = Vec::new();
        let list: Vec<Arc<Instance>> = self.instances.read().await.values().cloned().collect();
        for i in list {
            let vals = self.values(&i.manifest);
            if i.manifest.settings.iter().any(|s| {
                s["type"] == "vault"
                    && vals
                        .get(s["key"].as_str().unwrap_or(""))
                        .and_then(Value::as_str)
                        == Some(vault)
            }) {
                out.push(i.manifest.id.clone());
            }
        }
        out
    }

    // ── 목록 ──

    pub async fn list(&self) -> AppResult<Value> {
        let lang = self.lang();
        let st = self.read_state();
        let mut ids: Vec<String> = st.keys().cloned().collect();
        for d in state::dev_dirs() {
            if let Ok(m) = state::read_manifest(&d)
                && !ids.contains(&m.id)
            {
                ids.push(m.id);
            }
        }
        let secret_set: Vec<String> = self
            .ctx
            .secrets
            .list("plugins/")
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|k| k.as_str().to_string())
            .collect();
        let mut items = vec![crate::builtin_item(&self.ctx, &lang)];
        for id in ids {
            let s = st.get(&id).cloned().unwrap_or_default();
            let inst = self.instance(&id).await;
            let found = match &inst {
                Some(i) => Some((i.dir.clone(), i.manifest.clone(), i.dev)),
                None => state::current_dir(&self.ctx.paths, &id),
            };
            let Some((dir, m, dev)) = found else {
                items.push(json!({"id": id, "name": id, "installed": true, "broken": true, "error": s.error, "version": s.version}));
                continue;
            };
            let msgs = Messages::load(&dir, &lang);
            let skills: Vec<String> = std::fs::read_dir(dir.join("skills"))
                .map(|rd| {
                    let mut v: Vec<String> = rd
                        .flatten()
                        .filter(|e| e.path().is_dir())
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .collect();
                    v.sort();
                    v
                })
                .unwrap_or_default();
            let mcp = m.mcp.as_ref().map(|x| {
                let commands: Map<String, Value> = ["claude", "codex", "gemini", "generic"]
                    .iter()
                    .filter_map(|c| {
                        Some((c.to_string(), json!(mcp_command(c, &x.name, &id).ok()?)))
                    })
                    .collect();
                json!({"name": x.name, "commands": commands})
            });
            items.push(json!({
                "id": id,
                "name": msgs.text(&m.name),
                "description": m.description.as_deref().map(|d| msgs.text(d)),
                "category": m.category,
                "publisher": m.publisher,
                "version": m.version,
                "installed": true,
                "dev": dev,
                "active": inst.as_ref().is_some_and(|i| i.proc.as_ref().is_none_or(|p| p.is_alive())),
                "enabled": dev || s.enabled,
                "auto_update": s.auto_update,
                "latest": s.latest,
                "error": s.error,
                "delisted": s.delisted,
                "needs_consent": s.needs_consent,
                "menu": m.menu.as_ref().map(|x| json!({"section": x.section, "label": msgs.text(&x.label)})),
                "slots": m.slots,
                "ui": m.ui,
                "settings": m.settings.iter().map(|x| msgs.setting(x)).collect::<Vec<_>>(),
                "values": Value::Object(self.values(&m)),
                "secrets": m.secret_keys().iter().map(|k| json!({"key": k, "set": secret_set.contains(&format!("plugins/{id}/{k}"))})).collect::<Vec<_>>(),
                "methods": inst.as_ref().map(|i| i.methods.clone()).unwrap_or_default(),
                "skills": skills,
                "mcp": mcp,
                "permissions": m.permissions,
                "requires": m.requires,
                "platforms": m.platforms,
            }));
        }
        Ok(json!({"items": items, "dev": !state::dev_dirs().is_empty()}))
    }
}

/// 플러그인 프로세스 환경변수 (04 §5). 비밀 · `.env` 경로는 넘기지 않는다.
pub fn plugin_env(
    paths: &tting_os_config::Paths,
    m: &Manifest,
    dir: &Path,
    lang: &str,
) -> Vec<(String, String)> {
    let s = |p: PathBuf| p.to_string_lossy().to_string();
    vec![
        ("TTING_OS_PLUGIN_ID".into(), m.id.clone()),
        ("TTING_OS_PLUGIN_VERSION".into(), m.version.clone()),
        ("TTING_OS_PLUGIN_DIR".into(), s(dir.to_path_buf())),
        (
            "TTING_OS_PLUGIN_DATA".into(),
            s(paths.plugin_data_dir(&m.id)),
        ),
        (
            "TTING_OS_SKILLS_DIR".into(),
            s(paths.user_skills_dir().join("plugins").join(&m.id)),
        ),
        ("TTING_OS_LANG".into(), lang.to_string()),
        (
            "PATH".into(),
            tting_os_platform::user_path(std::env::var_os("PATH").as_deref())
                .to_string_lossy()
                .to_string(),
        ),
    ]
}

/// 클라이언트별 MCP 등록 명령 (04 §8). 플러그인이 업데이트돼도 명령은 그대로다.
pub fn mcp_command(client: &str, name: &str, id: &str) -> AppResult<String> {
    let server = format!("tting-os-{name}");
    Ok(match client {
        "claude" => format!("claude mcp add --scope user {server} -- tting-os plugin-mcp {id}"),
        "codex" => format!("codex mcp add {server} -- tting-os plugin-mcp {id}"),
        "gemini" => format!("gemini mcp add --scope user {server} tting-os plugin-mcp {id}"),
        "generic" => {
            json!({"mcpServers": {server: {"command": "tting-os", "args": ["plugin-mcp", id]}}})
                .to_string()
        }
        other => {
            return Err(AppError::invalid(format!("unknown client {other}"))
                .with_key("server.error.plugin_mcp_client", vars(&[("client", other)])));
        }
    })
}

fn models(cfg: &tting_os_config::Config) -> Value {
    json!({"conversation": cfg.models.conversation, "run": cfg.models.run_model(), "judge": cfg.models.judge, "batch": cfg.models.batch})
}

fn is_script_launcher(cmd: &str) -> bool {
    let lower = cmd.to_ascii_lowercase();
    cmd.contains(['/', '\\']) || lower.ends_with(".cmd") || lower.ends_with(".bat")
}

/// 셸 없이 실행한다 (b02 §3-3 `host.run`).
async fn host_run(p: &Value) -> AppResult<Value> {
    let cmd = p["cmd"].as_str().unwrap_or("");
    let args: Vec<String> = p["args"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let bin = tting_os_platform::resolve_bin(cmd);
    let ext = bin
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    if matches!(ext.as_deref(), Some("cmd" | "bat")) {
        return Err(AppError::forbidden(format!("{cmd} resolves to a script")));
    }
    let mut c = tokio::process::Command::new(&bin);
    tting_os_platform::prepare_tokio_command(&mut c);
    c.args(&args)
        .env_clear()
        .envs(crate::host::inherited_env())
        .env(
            "PATH",
            tting_os_platform::user_path(std::env::var_os("PATH").as_deref()),
        )
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    if let Some(cwd) = p["cwd"].as_str() {
        c.current_dir(cwd);
    }
    if let Some(env) = p["env"].as_object() {
        for (k, v) in env {
            if let Some(v) = v.as_str() {
                c.env(k, v);
            }
        }
    }
    let mut child = c
        .spawn()
        .map_err(|e| AppError::invalid(format!("{cmd} failed to start: {e}")))?;
    if let Some(mut si) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        let _ = si
            .write_all(p["stdin"].as_str().unwrap_or("").as_bytes())
            .await;
    }
    let t = Duration::from_millis(
        p["timeout_ms"]
            .as_u64()
            .unwrap_or(120_000)
            .clamp(100, 3_600_000),
    );
    let out = tokio::time::timeout(t, child.wait_with_output())
        .await
        .map_err(|_| AppError::invalid(format!("{cmd} timed out")))?
        .map_err(AppError::internal)?;
    Ok(json!({
        "code": out.status.code(),
        "stdout": String::from_utf8_lossy(&out.stdout),
        "stderr": String::from_utf8_lossy(&out.stderr),
    }))
}
