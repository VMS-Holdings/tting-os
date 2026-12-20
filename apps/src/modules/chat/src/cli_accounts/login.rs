//! 계정 더하기: 지금 로그인은 두고 새 계정으로 브라우저에서 로그인해 보관한다.

use super::live::{Live, Place, claude_who, codex_who, login_of};
use super::*;

const LOGIN_WAIT: Duration = Duration::from_secs(10 * 60);
/// agy 는 지금 로그인을 비워야 새로 로그인할 수 있다. 그동안 원래 로그인을 두는 자리.
const AGY_PENDING: &str = "agents/pending/agy";

fn not_read() -> AppError {
    AppError::unavailable("the new login could not be read")
        .with_key("server.error.agent_login_unreadable", Default::default())
}

impl Accounts {
    pub(super) fn not_waiting(&self, provider: &str) -> AppResult<()> {
        if self.state().waiting.contains_key(provider) {
            return Err(AppError::conflict("a sign-in is already in progress")
                .with_key("server.error.agent_login_busy", Default::default()));
        }
        Ok(())
    }

    pub(super) fn waiting_since(&self, provider: &str) -> Option<DateTime<Utc>> {
        self.state().waiting.get(provider).map(|w| w.since)
    }

    pub fn begin_login(&self, provider: &'static str) -> AppResult<()> {
        if !self.installed(provider) || !self.switchable(provider) {
            return Err(AppError::unavailable(format!(
                "{provider} does not support saved accounts"
            )));
        }
        self.not_waiting(provider)?;
        let w = Waiting {
            since: Utc::now(),
            cancel: Arc::default(),
        };
        self.state().waiting.insert(provider, w);
        Ok(())
    }

    pub fn cancel_login(&self, provider: &str) {
        if let Some(w) = self.state().waiting.get(provider) {
            w.cancel.notify_one();
        }
    }

    /// 브라우저 로그인이 끝나기를 기다린다. 취소하면 `None`.
    pub async fn sign_in(&self, provider: &'static str) -> AppResult<Option<Kept>> {
        let cancel = self
            .state()
            .waiting
            .get(provider)
            .map(|w| w.cancel.clone())
            .unwrap_or_default();
        let out = match provider {
            "claude" => self.sign_in_claude(&cancel).await,
            "antigravity" => self.sign_in_agy(&cancel).await,
            _ => self.sign_in_codex(&cancel).await,
        };
        self.state().waiting.remove(provider);
        out
    }

    /// 새 로그인과 지금 로그인을 보관한다. 로그인한 계정이 없었으면 새 계정을 바로 쓴다.
    pub async fn finish_login(&self, provider: &'static str, kept: &Kept) -> AppResult<()> {
        self.load().await?;
        self.keep(provider, kept).await?;
        if self.current(provider).is_none() {
            return self.swap(provider, kept).await;
        }
        self.keep_current(provider).await
    }

    async fn wait(
        &self,
        bin: &str,
        args: &[&str],
        env: &[(&str, String)],
        cancel: &Notify,
    ) -> AppResult<bool> {
        let args = argv(args);
        let o = tokio::select! {
            o = self.runner.run_env(bin, &args, env, LOGIN_WAIT) => o?,
            _ = cancel.notified() => return Ok(false),
        };
        if o.ok {
            return Ok(true);
        }
        let why = o.stderr.lines().last().unwrap_or_default();
        Err(AppError::unavailable(format!(
            "{bin}: {}",
            tting_task_manager_scrub::scrubbed_line(why, 200)
        )))
    }

    fn login_dir() -> AppResult<(tempfile::TempDir, PathBuf)> {
        let tmp = tempfile::Builder::new()
            .prefix("tting-task-manager-login-")
            .tempdir()
            .map_err(AppError::internal)?;
        let dir = tmp.path().canonicalize().map_err(AppError::internal)?;
        Ok((tmp, dir))
    }

    async fn sign_in_claude(&self, cancel: &Notify) -> AppResult<Option<Kept>> {
        let (_tmp, dir) = Self::login_dir()?;
        let env = [("CLAUDE_CONFIG_DIR", dir.to_string_lossy().to_string())];
        let args = ["auth", "login", "--claudeai"];
        if !self.wait("claude", &args, &env, cancel).await? {
            return Ok(None);
        }
        let (place, raw) = self.claude_item(Some(&dir)).await?;
        if let Place::Keychain(service) = &place {
            self.keychain().delete(service).await?;
        }
        let profile = read_json(&dir.join(".claude.json"))
            .and_then(|v| v.get("oauthAccount").cloned())
            .unwrap_or_default();
        let who = claude_who(&profile).ok_or_else(not_read)?;
        let live = Live {
            raw,
            profile,
            ..Default::default()
        };
        let login = login_of("claude", &live).ok_or_else(not_read)?;
        Ok(Some(Kept {
            who,
            login,
            acct: None,
            profile: live.profile,
        }))
    }

    async fn sign_in_codex(&self, cancel: &Notify) -> AppResult<Option<Kept>> {
        let (_tmp, dir) = Self::login_dir()?;
        let env = [("CODEX_HOME", dir.to_string_lossy().to_string())];
        let args = ["login", "-c", "cli_auth_credentials_store=\"file\""];
        if !self.wait("codex", &args, &env, cancel).await? {
            return Ok(None);
        }
        let login = std::fs::read_to_string(dir.join("auth.json")).map_err(|_| not_read())?;
        Ok(Some(Kept {
            who: codex_who(&login).ok_or_else(not_read)?,
            login,
            acct: None,
            profile: Value::Null,
        }))
    }

    async fn sign_in_agy(&self, cancel: &Notify) -> AppResult<Option<Kept>> {
        let pending = SecretKey::parse(AGY_PENDING)?;
        let before = self.live("antigravity").await?;
        if before.raw.is_some() {
            let text = serde_json::to_string(&before).map_err(AppError::internal)?;
            self.secrets.set(&pending, SecretString::new(text)).await?;
            self.put_live("antigravity", &Live::default()).await?;
        }
        let out = self.read_new_agy(cancel).await;
        if before.raw.is_some() {
            self.put_live("antigravity", &before).await?;
            self.secrets.delete(&pending).await?;
        }
        out
    }

    async fn read_new_agy(&self, cancel: &Notify) -> AppResult<Option<Kept>> {
        if !self.wait("agy", &["login"], &[], cancel).await? {
            return Ok(None);
        }
        let who = self.agy_who().await?.ok_or_else(not_read)?;
        let live = self.live("antigravity").await?;
        Ok(Some(Kept {
            who,
            login: live.raw.ok_or_else(not_read)?,
            acct: live.acct,
            profile: Value::Null,
        }))
    }

    /// agy 로그인 도중에 앱이 꺼졌으면 원래 로그인을 돌려놓는다.
    pub(super) async fn recover_agy(&self) -> AppResult<()> {
        let pending = SecretKey::parse(AGY_PENDING)?;
        if let Some(v) = self.secrets.get(&pending).await? {
            let before: Live = serde_json::from_str(v.expose())?;
            self.put_live("antigravity", &before).await?;
            self.secrets.delete(&pending).await?;
        }
        Ok(())
    }
}
