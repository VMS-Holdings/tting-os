//! 활성 인스턴스: 띄우기 · 역호출(`host.*`) · 호출 · 페이지 · tick.

use super::*;
use tting_task_manager_model::catalog;

impl PluginService {
    pub fn values(&self, m: &Manifest) -> Map<String, Value> {
        let mut out = m.defaults();
        let cfg =
            tting_task_manager_config::load(&self.ctx.paths).unwrap_or_else(|_| self.ctx.config());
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

    pub(super) fn vaults(&self, m: &Manifest) -> Map<String, Value> {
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

    fn skill_dirs(&self, m: &Manifest, dir: &Path) -> std::collections::BTreeMap<String, PathBuf> {
        let overrides = self
            .values(m)
            .get("skills")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        crate::skills::resolve(
            &dir.join("skills"),
            &self.user_skills_root(&m.id),
            &overrides,
        )
    }

    pub(super) fn host_object(&self, m: &Manifest, dir: &Path) -> Value {
        let cfg = self.ctx.config();
        let values = self.values(m);
        let skill_dirs = self.skill_dirs(m, dir);
        json!({
            "id": m.id, "version": m.version,
            "dir": dir, "data_dir": self.ctx.paths.plugin_data_dir(&m.id),
            "db_path": self.ctx.paths.plugin_db_file(&m.id),
            "skills_dir": self.user_skills_root(&m.id),
            "skill_dirs": skill_dirs,
            "page_base_url": self.page_base(&m.id),
            "config": values,
            "vaults": self.vaults(m),
            "vault_access": m.vault_access(),
            "models": catalog::system(&cfg.models),
            "lang": self.lang(),
            "platform": self.platform,
            "paths_sep": tting_task_manager_platform::PATH_SEPARATOR,
        })
    }

    pub(super) async fn activate(&self, dir: &Path, dev: bool) -> AppResult<Arc<Instance>> {
        let m = state::read_manifest(dir)?;
        crate::storage::prepare(&self.ctx.paths, &m.id, dir)?;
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
                events: false,
                tools: vec![],
                builtin: false,
            }));
        };
        let spec = SpawnSpec {
            program: tting_task_manager_platform::plugin_bin(dir, &server.bin),
            args: server.args.clone(),
            cwd: dir.to_path_buf(),
            env: plugin_env(&self.ctx.paths, &m, dir, &self.lang()),
            log: self
                .ctx
                .paths
                .logs_dir()
                .join(format!("plugin-{}.log", m.id)),
            sandbox: crate::confine::policy(
                &self.ctx.paths,
                &self.ctx.config(),
                &m,
                dir,
                self.skill_dirs(&m, dir).into_values().collect(),
            ),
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
            events: r["events"].as_bool().unwrap_or(false),
            tools: r["tools"].as_array().cloned().unwrap_or_default(),
            builtin: false,
        }))
    }

    pub(super) async fn deactivate(&self, id: &str) {
        self.drop_tools(id);
        let inst = self.instances.write().await.remove(id);
        if let Some(i) = inst
            && let Some(p) = &i.proc
        {
            p.shutdown().await;
        }
    }

    pub(super) async fn start(&self, dir: &Path, dev: bool) -> AppResult<()> {
        let inst = self.activate(dir, dev).await?;
        let id = inst.manifest.id.clone();
        self.deactivate(&id).await;
        self.keep(id, inst).await;
        Ok(())
    }

    /// 켜진 것으로 올린다. 시작 · 설치 · 업데이트가 모두 여기를 지난다.
    pub(super) async fn keep(&self, id: String, inst: Arc<Instance>) {
        self.put_tools(&inst);
        self.instances.write().await.insert(id, inst);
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
            if dev_ids.contains(&id) {
                continue;
            }
            if crate::superseded(&id) {
                if let Err(e) = self.remove(&id).await {
                    tracing::warn!(plugin = %id, error = %e, "removing a plugin that is now part of the app failed");
                }
                continue;
            }
            if !st.enabled {
                continue;
            }
            let Some(ver) = st.version.clone() else {
                continue;
            };
            let r = self.start(&self.installed_dir(&id, &ver), false).await;
            let _ = self.update_state(&id, |s| s.error = r.err().map(|e| e.to_string()));
        }
    }

    pub(super) async fn instance(&self, id: &str) -> Option<Arc<Instance>> {
        if id == crate::BUILTIN_ID {
            return Some(self.builtin.clone());
        }
        self.instances.read().await.get(id).cloned()
    }

    pub async fn shutdown_all(&self) {
        let ids: Vec<String> = self.instances.read().await.keys().cloned().collect();
        for id in ids {
            self.deactivate(&id).await;
        }
    }

    pub(super) fn reverse(&self, m: Manifest) -> Reverse {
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

    pub(super) async fn handle_reverse(
        &self,
        m: &Manifest,
        method: &str,
        p: Value,
    ) -> Result<Value, (i64, String)> {
        let user = |e: AppError| (USER_ERROR, e.to_string());
        let forbidden = |what: String| Err((USER_ERROR, format!("forbidden: {what}")));
        match method {
            "host.config" => Ok(Value::Object(self.values(m))),
            "host.models" => Ok(json!(catalog::system(&self.ctx.config().models))),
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
                let lang = self.lang();
                let out = tting_task_manager_model::run_json(tting_task_manager_model::ModelCall {
                    model: &model,
                    system: p["system"].as_str().unwrap_or(""),
                    input: p["input"].as_str().unwrap_or(""),
                    schema: &schema,
                    timeout: Duration::from_secs(
                        p["timeout_s"].as_u64().unwrap_or(180).clamp(5, 1800),
                    ),
                    language: &lang,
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
                    plugin = %m.id,
                    target = p["target"].as_str().unwrap_or(""),
                    message = %tting_task_manager_scrub::scrubbed_line(p["message"].as_str().unwrap_or(""), 2000),
                    "plugin say"
                );
                Ok(Value::Null)
            }
            "host.notify" => {
                let dir = self.instance(&m.id).await.map(|i| i.dir.clone());
                let msgs = Messages::load(&dir.unwrap_or_default(), &self.lang());
                let key = p["key"].as_str().unwrap_or("");
                let empty = Map::new();
                let text = tting_task_manager_base::text::clip(
                    &msgs.format(key, p["vars"].as_object().unwrap_or(&empty)),
                    NOTIFY_MAX_CHARS,
                );
                let level = match p["level"].as_str() {
                    Some("ok") => NoticeLevel::Ok,
                    Some("warn") => NoticeLevel::Warn,
                    Some("error") => NoticeLevel::Error,
                    _ => NoticeLevel::Info,
                };
                self.notice(
                    level,
                    "plugins.notice",
                    json!({"plugin": msgs.text(&m.name), "text": tting_task_manager_scrub::scrub(&text)}),
                    "plugin",
                    &m.id,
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
                if !m.secret_keys().iter().any(|k| k == key) && !settings::is_own_secret(key) {
                    return forbidden(format!("secret {key} is not declared"));
                }
                let k = secret_key(&m.id, key).map_err(user)?;
                let v = self.ctx.secrets.get(&k).await.map_err(user)?;
                Ok(json!({"value": v.as_ref().map(SecretString::expose)}))
            }
            "host.set_secret" => self.set_own_secret(m, &p).await.map_err(user),
            "host.account" => Ok(json!({"country": self.country.get(&self.ctx).await})),
            "host.call" => {
                let method = p["method"].as_str().unwrap_or("");
                let args = p.get("args").cloned().unwrap_or(json!({}));
                Box::pin(self.host_call(&m.id, method, args, crate::access::Origin::Process))
                    .await
                    .map_err(user)
            }
            "host.t" => {
                let key = p["key"].as_str().unwrap_or("");
                let v: tting_task_manager_i18n::Vars = p["vars"]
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
                    Some(a) => {
                        match tting_task_manager_accounts::access_token(&self.ctx, &a, None).await {
                            Ok(t) => Ok(json!({"access_token": t})),
                            Err(_) => Err((NOT_CONNECTED, "not_connected".into())),
                        }
                    }
                    None => Err((NOT_CONNECTED, "not_connected".into())),
                }
            }
            _ => Err((-32601, format!("method not found: {method}"))),
        }
    }

    pub async fn call(&self, id: &str, method: &str, args: Value) -> AppResult<Value> {
        let inst = self.instance(id).await.ok_or_else(|| not_running(id))?;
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

    /// 정적 UI 폴더: `ui` 의 부모, `ui` 가 없고 보기만 있으면 `ui/`.
    pub async fn ui_root(&self, id: &str) -> AppResult<Value> {
        let inst = self
            .instance(id)
            .await
            .filter(|i| !i.builtin)
            .ok_or_else(|| not_running(id))?;
        let (root, entry) = ui_parts(&inst.manifest).ok_or_else(|| no_ui(id))?;
        Ok(json!({
            "root": inst.dir.join(root),
            "entry": entry,
            "version": inst.manifest.version, "dev": inst.dev,
        }))
    }

    /// 플러그인 화면 `init` 에 싣는 것: 문구 · 언어 · 진입 파일 · 이벤트를 받을 범위.
    pub async fn frame(&self, id: &str, view: Option<&str>) -> AppResult<Value> {
        let inst = self.instance(id).await.ok_or_else(|| not_running(id))?;
        let (root, menu_entry) = ui_parts(&inst.manifest).ok_or_else(|| no_ui(id))?;
        let entry = match view {
            None => menu_entry.ok_or_else(|| no_ui(id))?,
            Some(v) => {
                let spec = inst
                    .manifest
                    .views
                    .iter()
                    .find(|x| x.id == v)
                    .ok_or_else(|| no_ui(id))?;
                Path::new(&spec.entry)
                    .strip_prefix(&root)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .map_err(|_| no_ui(id))?
            }
        };
        let lang = self.lang();
        let msgs = self.messages(&inst);
        let header = inst.manifest.menu.as_ref().map(|m| m.header);
        Ok(json!({
            "id": id, "name": msgs.text(&inst.manifest.name), "view": view,
            "builtin": inst.builtin, "files": inst.manifest.keeps_files(),
            "header": header.unwrap_or_default(),
            "entry": entry, "version": inst.manifest.version, "dev": inst.dev,
            "lang": lang, "dir": "ltr",
            "locale_messages": if inst.builtin { json!({}) } else { msgs.raw().clone() },
            "scopes": self.open_scopes(&inst.manifest, inst.builtin),
        }))
    }

    pub async fn tick_all(&self) {
        self.sync_lang().await;
        let list: Vec<Arc<Instance>> = self.instances.read().await.values().cloned().collect();
        let now = Utc::now().to_rfc3339();
        for i in list.into_iter().filter(|i| i.tick) {
            if let Some(p) = &i.proc
                && let Err(e) = p.request("tick", json!({"now": now}), TICK_TIMEOUT).await
            {
                tracing::warn!(plugin = %i.manifest.id, error = %e, "plugin tick failed");
            }
        }
    }

    /// 화면 언어가 바뀌었으면 켜진 플러그인에 `lang_changed`.
    pub async fn sync_lang(&self) {
        let now = self.ctx.lang();
        if now == self.lang() {
            return;
        }
        *self.lang.write().expect("lang") = now.clone();
        let list: Vec<Arc<Instance>> = self.instances.read().await.values().cloned().collect();
        for i in list {
            self.put_tools(&i);
            if let Some(p) = &i.proc {
                let _ = p
                    .request("lang_changed", json!({"lang": now}), NOTIFY_TIMEOUT)
                    .await;
            }
        }
    }
}

fn no_ui(id: &str) -> AppError {
    AppError::not_found(format!("{id} has no screen"))
        .with_key("server.error.plugin_no_ui", vars(&[("id", id)]))
}

/// (정적 UI 폴더, 메뉴 화면 파일). 보기 `entry` 는 이 폴더 안에 있어야 한다.
fn ui_parts(m: &Manifest) -> Option<(PathBuf, Option<String>)> {
    match m.ui.as_deref() {
        Some(ui) => {
            let p = Path::new(ui);
            Some((
                p.parent().unwrap_or(Path::new("")).to_path_buf(),
                p.file_name().map(|f| f.to_string_lossy().to_string()),
            ))
        }
        None if !m.views.is_empty() => Some((PathBuf::from("ui"), None)),
        None => None,
    }
}

fn is_script_launcher(cmd: &str) -> bool {
    let lower = cmd.to_ascii_lowercase();
    cmd.contains(['/', '\\']) || lower.ends_with(".cmd") || lower.ends_with(".bat")
}

/// 셸 없이 실행한다 (`host.run`).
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
    let bin = tting_task_manager_platform::resolve_bin(cmd);
    let ext = bin
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    if matches!(ext.as_deref(), Some("cmd" | "bat")) {
        return Err(AppError::forbidden(format!("{cmd} resolves to a script")));
    }
    let mut c = tokio::process::Command::new(&bin);
    tting_task_manager_platform::prepare_tokio_command(&mut c);
    c.args(&args)
        .env_clear()
        .envs(crate::host::inherited_env())
        .env(
            "PATH",
            tting_task_manager_platform::user_path(std::env::var_os("PATH").as_deref()),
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
