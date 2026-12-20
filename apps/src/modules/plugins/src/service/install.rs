//! 설치 · 업데이트 · 롤백 · 지우기 · 켜고 끄기 · 자동 업데이트.

use super::*;

impl PluginService {
    pub(super) async fn stage(&self, id: &str, ver: &str, asset: &Asset) -> AppResult<Manifest> {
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
                && !tting_task_manager_platform::plugin_bin(&dir, &s.bin).is_file()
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

    pub(super) async fn commit_staged(&self, id: &str, ver: &str) -> AppResult<PathBuf> {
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

    pub(super) fn consent_payload(&self, m: &Manifest, digest: &str) -> Value {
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

    pub(super) fn staged_dir_for(&self, id: &str, ver: &str) -> Option<PathBuf> {
        self.staged
            .try_lock()
            .ok()?
            .get(&format!("{id}@{ver}"))
            .map(|s| s.dir.clone())
    }

    /// 앱의 기본 기능이 된 플러그인은 새로 깔거나 켜지 않는다.
    fn guard_live(&self, id: &str) -> AppResult<()> {
        if crate::superseded(id) && state::dev_dir(id).is_none() {
            return Err(AppError::forbidden(format!("{id} is part of the app"))
                .with_key("server.error.plugin_superseded", vars(&[("id", id)])));
        }
        Ok(())
    }

    pub(super) fn guard_installable(&self, id: &str) -> AppResult<()> {
        if id == crate::BUILTIN_ID {
            return Err(AppError::forbidden("built-in plugin")
                .with_key("server.error.plugin_builtin", vars(&[("id", id)])));
        }
        if state::dev_dir(id).is_some() {
            return Err(
                AppError::conflict(format!("{id} runs from TTING_TASK_MANAGER_PLUGIN_DEV"))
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
        self.guard_live(id)?;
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
        self.guard_live(id)?;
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

    /// 새 버전을 켠다. 활성화가 실패하면 직전 버전으로 되돌린다.
    pub(super) async fn switch_to(&self, id: &str, ver: &str, granted: &str) -> AppResult<Value> {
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
                self.changed();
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
                        let mut s = state::read_for_update(&self.ctx.paths)?;
                        s.remove(id);
                        state::write(&self.ctx.paths, &s)?;
                    }
                }
                self.notice(
                    NoticeLevel::Error,
                    "plugins.notice_activate_failed",
                    json!({"id": id, "version": ver}),
                    "plugins",
                    id,
                );
                Err(e)
            }
        }
    }

    pub(super) fn prune_versions(&self, id: &str, keep: &[Option<String>]) {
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
        let mut s = state::read_for_update(&self.ctx.paths)?;
        s.remove(id);
        state::write(&self.ctx.paths, &s)?;
        if let Ok(keys) = self.ctx.secrets.list(&state::secret_prefix(id)).await {
            for k in keys {
                let _ = self.ctx.secrets.delete(&k).await;
            }
        }
        self.changed();
        Ok(json!({"id": id, "removed": true}))
    }

    pub async fn toggle(&self, id: &str, enabled: bool) -> AppResult<Value> {
        let _g = self.ops.lock().await;
        if let Some((dir, _)) = state::dev_dir(id) {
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
            self.guard_live(id)?;
            if st.delisted.as_deref() == Some("security") {
                return Err(delisted(id));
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
        self.changed();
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
                || crate::superseded(&id)
                || state::dev_dir(&id).is_some()
                || st
                    .checked_at
                    .is_some_and(|t| now - t < chrono::Duration::hours(UPDATE_EVERY_H))
            {
                continue;
            }
            match self.update(&id, None).await {
                Ok(v) if v["status"] == "consent_required" => {
                    self.notice(
                        NoticeLevel::Warn,
                        "plugins.notice_needs_consent",
                        json!({"id": id, "version": v["version"]}),
                        "plugins",
                        &id,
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
}
