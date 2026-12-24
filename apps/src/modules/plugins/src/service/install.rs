//! 설치 · 업데이트 · 롤백 · 지우기 · 켜고 끄기.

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
            return Err(AppError::conflict(format!(
                "{id} runs from TTING_TASK_MANAGER_PLUGIN_DEV"
            ))
            .with_key("server.error.plugin_dev", vars(&[("id", id)])));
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

    /// 새 버전으로 올린다. 못 올렸으면 까닭을 남겨 화면이 다시 시도할 길과 함께 보인다.
    pub async fn update(&self, id: &str, consent: Option<&str>) -> AppResult<Value> {
        self.guard_installable(id)?;
        self.guard_live(id)?;
        let st = self
            .read_state()
            .get(id)
            .cloned()
            .ok_or_else(|| not_installed(id))?;
        let out = self.update_from(id, &st, consent).await;
        self.update_state(id, |s| {
            s.update_error = out.as_ref().err().map(|e| json!(e));
        })?;
        self.changed();
        out
    }

    async fn update_from(
        &self,
        id: &str,
        st: &PluginState,
        consent: Option<&str>,
    ) -> AppResult<Value> {
        let reg = self.registry(true).await?;
        let p = self.find(&reg, id)?;
        let (v, asset) = self.pick(p, None)?;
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
            return Ok(self.consent_payload(&m, &digest));
        }
        let _g = self.ops.lock().await;
        self.commit_staged(id, &v.version).await?;
        let out = self.switch_to(id, &v.version, &digest).await?;
        if !st.enabled {
            self.deactivate(id).await;
            self.update_state(id, |s| s.enabled = false)?;
        }
        Ok(out)
    }

    /// 새 버전을 켠다. 활성화가 실패하면 직전 버전으로 되돌린다.
    pub(super) async fn switch_to(&self, id: &str, ver: &str, granted: &str) -> AppResult<Value> {
        let before = self.read_state().get(id).cloned().unwrap_or_default();
        let prev = before.version;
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
                    s.enabled = true;
                    s.error = None;
                    s.granted = Some(granted.to_string());
                })?;
                self.ctx.events.resolved(&update_subject(id));
                self.prune_versions(id, &[Some(ver.to_string()), prev.clone()]);
                self.changed();
                Ok(json!({"status": "installed", "id": id, "version": ver}))
            }
            Err(e) => {
                if prev.as_deref() != Some(ver) {
                    let _ = std::fs::remove_dir_all(&dir);
                }
                match &prev {
                    Some(p) if before.enabled => {
                        let back = self.start(&self.installed_dir(id, p), false).await;
                        if let Err(e2) = &back {
                            tracing::warn!(plugin = id, error = %e2, "rollback restart failed");
                        }
                        self.update_state(id, |s| s.error = back.err().map(|e2| e2.to_string()))?;
                    }
                    Some(_) => {}
                    None => {
                        let mut s = state::read_for_update(&self.ctx.paths)?;
                        s.remove(id);
                        state::write(&self.ctx.paths, &s)?;
                    }
                }
                if prev.is_some() {
                    self.notice(
                        NoticeLevel::Error,
                        "plugins.notice_activate_failed",
                        json!({"id": id, "version": ver}),
                        "plugins",
                        id,
                    );
                }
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
        self.ctx.events.resolved(&update_subject(id));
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
}
