//! CLI 가 지금 쓰는 로그인을 읽고, 보관한 것으로 바꿔 끼운다.

use base64::Engine as _;

use super::*;

/// Claude Code 의 로그인 키체인 항목. 설정 폴더를 바꾸면 `-<폴더 경로 sha256 앞 8자>` 가 붙는다.
const CLAUDE_SERVICE: &str = "Claude Code-credentials";
const AGY_SERVICE: &str = "gemini";
/// Claude 로그인 항목에서 계정에 딸린 칸. 나머지(MCP 로그인 등)는 전환해도 그대로 둔다.
const CLAUDE_KEYS: [&str; 3] = ["claudeAiOauth", "organizationUuid", "trustedDeviceToken"];
const SEC_TIMEOUT: Duration = Duration::from_secs(15);
/// `security -i` 가 한 줄로 받는 길이.
const SEC_LINE: usize = 4000;
/// 키체인에 다시 쓰기까지 쉬는 시간. 끊은 CLI 가 막 새 토큰을 적은 때와 겹칠 수 있다.
const SEC_AGAIN: Duration = Duration::from_millis(250);
const SEC_TRIES: usize = 3;

/// 로그인 한 벌. `raw` 는 CLI 가 둔 항목 전체, `profile` 은 `~/.claude.json` 의 `oauthAccount`.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Live {
    pub raw: Option<String>,
    pub acct: Option<String>,
    pub profile: Value,
}

pub(super) enum Place {
    Keychain(String),
    File(PathBuf),
}

/// `security` CLI 로 다루는 macOS 키체인.
pub(super) struct Keychain<'a> {
    r: &'a dyn Runner,
}

static ACCT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""acct"<blob>="([^"]*)""#).expect("re"));

impl Keychain<'_> {
    async fn find(&self, service: &str, value: bool) -> AppResult<Option<Out>> {
        let mut args = argv(&["find-generic-password", "-s", service]);
        if value {
            args.push("-w".into());
        }
        let o = self.r.run("security", &args, None, SEC_TIMEOUT).await?;
        if !o.ok && !o.stderr.is_empty() && !o.stderr.contains("could not be found") {
            return Err(AppError::unavailable(format!(
                "keychain read failed ({service}): {}",
                tting_task_manager_scrub::scrubbed_line(&o.stderr, 200)
            )));
        }
        Ok(o.ok.then_some(o))
    }

    async fn read(&self, service: &str) -> AppResult<Option<String>> {
        let o = self.find(service, true).await?;
        Ok(o.map(|o| o.stdout.trim_end_matches('\n').to_string()))
    }

    async fn account(&self, service: &str) -> AppResult<Option<String>> {
        let o = self.find(service, false).await?;
        Ok(o.and_then(|o| {
            let all = format!("{}\n{}", o.stdout, o.stderr);
            ACCT_RE.captures(&all).map(|c| c[1].to_string())
        }))
    }

    /// 덮어쓰기 (`-U`). 기존 항목의 계정 이름을 그대로 쓴다 (다르면 항목이 둘이 된다).
    /// 값은 명령줄에 드러나지 않게 표준 입력으로 준다. 긴 값만 명령줄로 준다.
    async fn write(&self, service: &str, acct: Option<&str>, secret: &str) -> AppResult<()> {
        let acct = self
            .account(service)
            .await?
            .or_else(|| acct.map(String::from))
            .or_else(|| std::env::var("USER").ok())
            .unwrap_or_else(|| "tting-task-manager".into());
        let mut tried = 0;
        loop {
            tried += 1;
            let Some(why) = self.write_once(service, &acct, secret).await? else {
                return Ok(());
            };
            if tried == SEC_TRIES {
                return Err(AppError::unavailable(format!(
                    "keychain write failed ({service}): {why}"
                )));
            }
            tracing::warn!(service, why, tried, "keychain write failed; trying again");
            tokio::time::sleep(SEC_AGAIN).await;
        }
    }

    /// 쓰고 다시 읽어 맞는지 본다. 쓰지 못했으면 그 까닭. `security` 는 까닭 없이 실패하기도 한다.
    async fn write_once(
        &self,
        service: &str,
        acct: &str,
        secret: &str,
    ) -> AppResult<Option<String>> {
        let hex: String = secret.bytes().map(|b| format!("{b:02x}")).collect();
        let line = format!("add-generic-password -U -a \"{acct}\" -s \"{service}\" -X \"{hex}\"\n");
        let o = if line.len() <= SEC_LINE {
            self.r
                .run("security", &argv(&["-i"]), Some(&line), SEC_TIMEOUT)
                .await?
        } else {
            let args = [
                "add-generic-password",
                "-U",
                "-a",
                acct,
                "-s",
                service,
                "-X",
                &hex,
            ];
            self.r
                .run("security", &argv(&args), None, SEC_TIMEOUT)
                .await?
        };
        let now = self.read(service).await?;
        let read = match &now {
            None => "the item is missing",
            Some(v) if v == secret => "the item is as written",
            Some(_) if plain(now.clone()).as_deref() == Some(secret) => "the item is as written",
            Some(_) => "the item holds something else",
        };
        if o.ok && read == "the item is as written" {
            return Ok(None);
        }
        let said = tting_task_manager_scrub::scrubbed_line(&o.stderr, 200);
        let said = match (o.ok, said.is_empty()) {
            (_, false) => said,
            (true, true) => "security reported no error".into(),
            (false, true) => "security failed without a message".into(),
        };
        Ok(Some(format!("{said}; {read}")))
    }

    pub(super) async fn delete(&self, service: &str) -> AppResult<()> {
        let args = argv(&["delete-generic-password", "-s", service]);
        self.r
            .run("security", &args, None, SEC_TIMEOUT)
            .await
            .map(drop)
    }
}

/// `security -w` 는 ASCII 가 아닌 값을 16진수로 준다.
fn plain(v: Option<String>) -> Option<String> {
    let v = v?;
    let hex = v.len() % 2 == 0 && !v.is_empty() && v.bytes().all(|b| b.is_ascii_hexdigit());
    let bytes = hex.then(|| {
        (0..v.len())
            .step_by(2)
            .filter_map(|i| u8::from_str_radix(&v[i..i + 2], 16).ok())
            .collect::<Vec<u8>>()
    });
    Some(bytes.and_then(|b| String::from_utf8(b).ok()).unwrap_or(v))
}

fn object(text: &str) -> Option<serde_json::Map<String, Value>> {
    match serde_json::from_str(text) {
        Ok(Value::Object(m)) => Some(m),
        _ => None,
    }
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(String::from)
}

/// 보관할 부분. 구독 로그인이 아니면(API 키 로그인) `None`.
pub(super) fn login_of(provider: &str, live: &Live) -> Option<String> {
    let raw = live.raw.as_deref()?;
    if provider != "claude" {
        return Some(raw.to_string());
    }
    let mut m = object(raw)?;
    m.get("claudeAiOauth")?.get("accessToken")?.as_str()?;
    m.retain(|k, _| CLAUDE_KEYS.contains(&k.as_str()));
    Some(Value::Object(m).to_string())
}

pub(super) fn with_login(provider: &str, before: &Live, kept: &Kept) -> AppResult<Live> {
    if provider != "claude" {
        return Ok(Live {
            raw: Some(kept.login.clone()),
            acct: kept.acct.clone(),
            profile: Value::Null,
        });
    }
    let mut m = match before.raw.as_deref() {
        Some(raw) => object(raw).ok_or_else(|| {
            AppError::unavailable("the Claude Code login is not in a known format")
        })?,
        None => Default::default(),
    };
    m.retain(|k, _| !CLAUDE_KEYS.contains(&k.as_str()));
    m.extend(object(&kept.login).unwrap_or_default());
    Ok(Live {
        raw: Some(Value::Object(m).to_string()),
        acct: before.acct.clone(),
        profile: kept.profile.clone(),
    })
}

pub(super) fn claude_who(profile: &Value) -> Option<Who> {
    let account = text(profile, "accountUuid")?;
    let org = text(profile, "organizationUuid").unwrap_or_default();
    Some(Who::new(
        &format!("{account}:{org}"),
        text(profile, "emailAddress"),
        text(profile, "organizationName"),
    ))
}

pub(super) fn codex_who(auth: &str) -> Option<Who> {
    let v = Value::Object(object(auth)?);
    let id = text(v.get("tokens")?, "account_id")?;
    let email = v
        .pointer("/tokens/id_token")
        .and_then(Value::as_str)
        .and_then(|t| t.split('.').nth(1))
        .and_then(|p| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(p)
                .ok()
        })
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|c| text(&c, "email"));
    Some(Who::new(&id, email, None))
}

impl Accounts {
    pub(super) fn keychain(&self) -> Keychain<'_> {
        Keychain {
            r: self.runner.as_ref(),
        }
    }

    fn codex_file(&self) -> PathBuf {
        self.home.codex_dir().join("auth.json")
    }

    /// Codex 가 로그인을 OS 키 저장소에 두면 바꿔 끼울 수 없다.
    pub(super) fn codex_keyring(&self) -> bool {
        let store = std::fs::read_to_string(self.home.codex_dir().join("config.toml"))
            .unwrap_or_default()
            .lines()
            .find_map(|l| {
                let (k, v) = l.split('#').next()?.split_once('=')?;
                (k.trim() == "cli_auth_credentials_store")
                    .then(|| v.trim().trim_matches(['"', '\'']).to_string())
            });
        match store.as_deref() {
            Some("file") => false,
            Some("keyring") => true,
            _ => !self.codex_file().is_file(),
        }
    }

    pub(super) fn switchable(&self, provider: &str) -> bool {
        match provider {
            "claude" => true,
            "antigravity" => self.runner.has_keychain(),
            "codex" => !self.codex_keyring(),
            _ => false,
        }
    }

    /// 지금 로그인한 계정. agy 는 [`refresh_who`](Self::refresh_who) 가 마지막으로 읽은 것.
    pub fn current(&self, provider: &str) -> Option<Who> {
        match provider {
            "claude" => claude_who(read_json(&self.home.claude_json())?.get("oauthAccount")?),
            "antigravity" => self.state().agy.clone(),
            "codex" => codex_who(&std::fs::read_to_string(self.codex_file()).ok()?),
            _ => None,
        }
    }

    /// 로그인했는가. 읽지 못하면 앞서 읽은 것을 그대로 둔다.
    pub async fn refresh_who(&self, provider: &str) -> AppResult<bool> {
        if provider == "antigravity" && self.installed(provider) {
            let who = self.agy_who().await?;
            self.state().agy = who;
        }
        Ok(self.current(provider).is_some())
    }

    /// 구독 계정이 아닌 로그인(API 키 · Bedrock · Vertex)까지 센다.
    pub(super) async fn claude_auth(&self) -> AppResult<bool> {
        let args = argv(&["auth", "status", "--json"]);
        let o = self
            .runner
            .run("claude", &args, None, Duration::from_secs(15))
            .await?;
        Ok(object(&o.stdout).map_or(o.ok, |v| v.get("loggedIn") == Some(&json!(true))))
    }

    pub(super) async fn agy_who(&self) -> AppResult<Option<Who>> {
        let args = argv(&["login", "--status"]);
        let o = self
            .runner
            .run("agy", &args, None, Duration::from_secs(30))
            .await?;
        let email = find_email(&format!("{}\n{}", o.stdout, o.stderr));
        Ok(email.map(|e| Who::new(&e, Some(e.clone()), None)))
    }

    /// Claude 로그인 항목이 있는 곳과 그 내용. `dir` 은 따로 로그인한 설정 폴더.
    pub(super) async fn claude_item(
        &self,
        dir: Option<&Path>,
    ) -> AppResult<(Place, Option<String>)> {
        let home = &self.home.claude;
        let dir = dir.or(home.custom.then_some(home.dir.as_path()));
        let service = match dir {
            Some(d) => format!(
                "{CLAUDE_SERVICE}-{}",
                &sha256_hex(d.to_string_lossy().as_bytes())[..8]
            ),
            None => CLAUDE_SERVICE.to_string(),
        };
        let keychain = self.runner.has_keychain();
        if keychain && let Some(v) = plain(self.keychain().read(&service).await?) {
            return Ok((Place::Keychain(service), Some(v)));
        }
        let file = dir
            .map_or_else(|| home.dir.clone(), Path::to_path_buf)
            .join(".credentials.json");
        match std::fs::read_to_string(&file) {
            Ok(t) => Ok((Place::File(file), Some(t))),
            Err(_) if keychain => Ok((Place::Keychain(service), None)),
            Err(_) => Ok((Place::File(file), None)),
        }
    }

    pub(super) async fn live(&self, provider: &str) -> AppResult<Live> {
        Ok(match provider {
            "claude" => Live {
                raw: self.claude_item(None).await?.1,
                acct: None,
                profile: read_json(&self.home.claude_json())
                    .and_then(|v| v.get("oauthAccount").cloned())
                    .unwrap_or_default(),
            },
            "antigravity" => Live {
                raw: self.keychain().read(AGY_SERVICE).await?,
                acct: self.keychain().account(AGY_SERVICE).await?,
                profile: Value::Null,
            },
            _ => Live {
                raw: std::fs::read_to_string(self.codex_file()).ok(),
                ..Default::default()
            },
        })
    }

    pub(super) async fn put_live(&self, provider: &str, live: &Live) -> AppResult<()> {
        let place = match provider {
            "claude" => self.claude_item(None).await?.0,
            "antigravity" => Place::Keychain(AGY_SERVICE.into()),
            _ => Place::File(self.codex_file()),
        };
        match (&place, &live.raw) {
            (Place::Keychain(s), Some(raw)) => {
                self.keychain().write(s, live.acct.as_deref(), raw).await?
            }
            (Place::Keychain(s), None) => self.keychain().delete(s).await?,
            (Place::File(f), Some(raw)) => write_private(f, raw)?,
            (Place::File(f), None) => drop(std::fs::remove_file(f)),
        }
        if provider == "claude" {
            let path = self.home.claude_json();
            let mut v = read_json(&path).unwrap_or_else(|| json!({}));
            match (&live.profile, v.as_object_mut()) {
                (Value::Null, Some(m)) => drop(m.remove("oauthAccount")),
                (p, _) => v["oauthAccount"] = p.clone(),
            }
            let text = serde_json::to_string_pretty(&v).map_err(AppError::internal)?;
            write_private(&path, &text)?;
        }
        Ok(())
    }

    /// 바꿔 끼운 뒤 CLI 가 말하는 계정이 `want` 인가. 계정을 알려 주지 않는 옛 CLI 는 그냥 둔다.
    pub(super) async fn check(&self, provider: &str, want: &Who) -> AppResult<()> {
        let got = match provider {
            "claude" => {
                let args = argv(&["auth", "status", "--json"]);
                let o = self
                    .runner
                    .run("claude", &args, None, Duration::from_secs(30))
                    .await?;
                match object(&o.stdout).map(Value::Object) {
                    Some(v) if v["loggedIn"] == true => text(&v, "email").or(want.email.clone()),
                    Some(_) => None,
                    None => return Ok(()),
                }
            }
            "antigravity" => self.agy_who().await?.and_then(|w| w.email),
            _ => self.current(provider).and_then(|w| w.email),
        };
        let same = match (&got, &want.email) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            (a, b) => a == b,
        };
        if same {
            return Ok(());
        }
        Err(AppError::conflict(format!(
            "after switching the CLI is not signed in as {}",
            want.name()
        ))
        .keyed("server.error.agent_switch_undone", "account", want.name()))
    }
}
