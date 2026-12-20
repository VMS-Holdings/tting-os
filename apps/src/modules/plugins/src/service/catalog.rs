//! 레지스트리 받기 · 검증 · 카탈로그.

use super::*;
use crate::registry::Signed;

impl PluginService {
    pub(super) async fn cache_load(&self, repo: &str) -> Option<Signed> {
        let db = self.ctx.app_sqlite().ok()?;
        crate::db::get(db, repo).await.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "plugin registry cache read failed");
            None
        })
    }

    async fn cached(&self, repo: &str) -> Option<Signed> {
        for name in tting_task_manager_config::plugin_repo_names(repo) {
            if let Some(s) = self.cache_load(&name).await {
                return Some(s);
            }
        }
        None
    }

    pub(super) async fn cache_store(&self, repo: &str, serial: u64, s: &Signed) {
        let Ok(db) = self.ctx.app_sqlite() else {
            return;
        };
        if let Err(e) = crate::db::put(db, repo, serial, s).await {
            tracing::warn!(error = %e, "plugin registry cache write failed");
        }
    }

    pub(super) async fn github_token(&self) -> Option<String> {
        let r = self.ctx.config().plugins.github_token_secret_ref?;
        let key = SecretKey::parse(&r).ok()?;
        let v = self.ctx.secrets.get(&key).await.ok()??;
        Some(v.expose().to_string())
    }

    pub(super) fn keys(&self) -> Vec<&str> {
        self.keys.iter().map(String::as_str).collect()
    }

    /// 마지막 레지스트리 오류 (doctor 가 본다).
    pub fn registry_error(&self) -> Option<String> {
        self.registry_error.read().expect("err").clone()
    }

    /// 검증된 레지스트리. 6시간 캐시. 받기 · 검증이 실패하면 이전 캐시를 쓴다.
    pub async fn registry(&self, refresh: bool) -> AppResult<Arc<Registry>> {
        let repo = self.repo();
        if self.registry.read().await.is_none()
            && let Some(s) = self.cached(&repo).await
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
            && registry::same_repo(&c.reg.repo, &repo)
        {
            return Ok(c.reg.clone());
        }
        let floor = self
            .registry
            .read()
            .await
            .as_ref()
            .filter(|c| registry::same_repo(&c.reg.repo, &repo))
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
                    Some(c) if registry::same_repo(&c.reg.repo, &repo) => Ok(c.reg.clone()),
                    _ => Err(e),
                }
            }
        }
    }

    /// 설치된 플러그인이 레지스트리에서 빠졌으면 표시하고, 사유가 `security` 면 끈다.
    pub(super) async fn apply_delisted(&self, reg: &Registry) {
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
                self.notice(
                    NoticeLevel::Error,
                    "plugins.notice_security_off",
                    json!({"id": id}),
                    "plugins",
                    &id,
                );
            }
            if let Err(e) = self.update_state(&id, |s| {
                s.delisted = reason.clone();
                if security {
                    s.enabled = false;
                }
            }) {
                tracing::warn!(plugin = %id, error = %e, "plugin state write failed");
            }
        }
        self.changed();
    }

    pub(super) fn beta(&self) -> bool {
        self.ctx.config().plugins.channel == "beta"
    }

    pub(super) fn find<'a>(&self, reg: &'a Registry, id: &str) -> AppResult<&'a RegPlugin> {
        if reg.delisted.iter().any(|d| d.id == id) {
            return Err(delisted(id));
        }
        reg.plugins
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| not_in_registry(id))
    }

    pub(super) fn pick<'a>(
        &self,
        p: &'a RegPlugin,
        want: Option<&str>,
    ) -> AppResult<(&'a registry::RegVersion, &'a Asset)> {
        let app = self.app_version.as_deref();
        registry::pick(p, &self.platform, app, self.beta(), want).ok_or_else(|| {
            match self.needs_app(p, want) {
                Some(min) => AppError::not_found(format!("{} needs app {min}", p.id)).with_key(
                    "server.error.plugin_needs_app",
                    vars(&[("id", &p.id), ("version", &min)]),
                ),
                None => AppError::not_found(format!("{} has no build for {}", p.id, self.platform))
                    .with_key(
                        "server.error.plugin_no_asset",
                        vars(&[("id", &p.id), ("platform", &self.platform)]),
                    ),
            }
        })
    }

    /// 앱이 낮아서만 못 까는 판이면 그 판의 최소 앱 버전.
    fn needs_app(&self, p: &RegPlugin, want: Option<&str>) -> Option<String> {
        self.app_version.as_ref()?;
        let (v, _) = registry::pick(p, &self.platform, None, self.beta(), want)?;
        v.min_app_version.clone()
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
            .filter(|p| !crate::superseded(&p.id))
            .filter(|p| p.channel != "beta" || self.beta())
            .map(|p| {
                let best = registry::pick(
                    p,
                    &self.platform,
                    self.app_version.as_deref(),
                    self.beta(),
                    None,
                );
                let needs_app = best.is_none().then(|| self.needs_app(p, None)).flatten();
                let unavailable = best.is_none().then(|| {
                    if needs_app.is_some() {
                        "app_version"
                    } else {
                        "platform"
                    }
                });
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
                    "unavailable": unavailable,
                    "min_app_version": needs_app,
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
}
