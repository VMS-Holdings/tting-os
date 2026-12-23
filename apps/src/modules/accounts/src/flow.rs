//! 브라우저 로그인: 서버 찾기 → 앱 등록(CIMD · DCR) → 인가 주소 → 콜백 · 토큰 교환 → 사람 확인 → 저장. GitHub 만 [`crate::gh`] 를 거친다.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{Config, EditOp, Paths};
use tting_task_manager_mcp::{Body, Http, Session};
use tting_task_manager_secrets::SecretStore;

use crate::clients::ClientCache;
use crate::device;
use crate::discover::{self, AuthServer};
use crate::gh::{self, GhWait};
use crate::names;
use crate::oauth::{Grant, TokenBundle, canonical_resource, pkce_challenge, random_token};
use crate::providers::{
    self, Auth, CUSTOM, CUSTOM_CAPS, CUSTOM_NAME_KEY, CUSTOM_OAUTH, CapScopes, Method, OAuth,
    PROVIDERS, Provider, TTING, TTING_NAME_KEY, TTING_OAUTH,
};
use crate::slack;
use crate::store::{self, AccountEntry, Identity, Owner, Save, Start};

pub const CALLBACK_PATH: &str = "/oauth/callback";
/// tting 이 정적 호스팅하는 CIMD 문서 (원본 `apps/oauth/client.json`).
pub const CIMD_URL: &str = "https://task-manager.tting.ai/oauth/client.json";
pub const CANCELED: &str = "server.error.oauth_canceled";
const PENDING_TTL: Duration = Duration::from_secs(15 * 60);
const CIMD_RETRY: Duration = Duration::from_secs(60);
static CIMD_HOSTED: LazyLock<Mutex<HashMap<String, (bool, Instant)>>> =
    LazyLock::new(Default::default);
/// RFC 8252 §7.3: `localhost` 이름이 아닌 루프백 IP 리터럴.
pub fn redirect_uri(app_port: u16) -> String {
    format!("http://127.0.0.1:{app_port}{CALLBACK_PATH}")
}

#[derive(Clone)]
pub struct Env {
    pub cfg: Config,
    pub paths: Paths,
    pub http: Arc<dyn Http>,
    pub secrets: Arc<dyn SecretStore>,
    pub clients: Arc<dyn ClientCache>,
    pub feeds: Arc<dyn tting_task_manager_feed::Feeds>,
    pub mailbox: Arc<dyn tting_task_manager_mail::Mailbox>,
    /// GitHub CLI. 설치돼 있지 않으면 없다.
    pub gh: Option<std::path::PathBuf>,
    pub redirect_uri: String,
    /// 보통 [`CIMD_URL`]. 시험은 로컬 주소를 넣는다.
    pub cimd_url: String,
    /// 기본 이름을 짓는 화면 언어
    pub lang: String,
}

impl Env {
    /// 이름을 안 정한 연결의 이름.
    pub(crate) fn default_name(&self, name_key: &str, identity: &Identity) -> String {
        let base = tting_task_manager_i18n::Catalog::embedded().t(
            &self.lang,
            name_key,
            &Default::default(),
        );
        names::for_account(&self.cfg, &base, &identity.label)
    }

    /// 화면 언어로 쓴 서비스 이름. 사람에게 보이는 오류 문구에 싣는다.
    pub(crate) fn service(&self, t: &Target) -> String {
        tting_task_manager_i18n::Catalog::embedded().t(&self.lang, t.name_key, &Default::default())
    }
}

/// 연결할 곳의 끝점 하나.
#[derive(Debug, Clone)]
pub struct TargetEndpoint {
    pub source: Option<&'static str>,
    /// MCP 로 말하는 끝점의 주소
    pub mcp_url: Option<String>,
    pub caps: &'static [CapScopes],
}

/// 브라우저로 로그인할 곳: 카탈로그의 서비스 또는 사용자 지정 MCP 주소.
#[derive(Debug, Clone)]
pub struct Target {
    pub provider: String,
    pub name_key: &'static str,
    /// 설정 `connections.<키>.setup`
    pub setup: &'static str,
    pub oauth: &'static OAuth,
    pub gh: bool,
    /// 사용자가 등록한 앱의 Client ID
    pub own_app: Option<String>,
    pub endpoints: Vec<TargetEndpoint>,
}

impl Target {
    pub fn builtin(p: &'static Provider) -> AppResult<Self> {
        let setup = p.setup(Some(providers::OAUTH))?;
        Ok(Self {
            provider: p.id.into(),
            name_key: p.name_key,
            oauth: setup
                .oauth()
                .ok_or_else(|| providers::no_browser_login(p.id))?,
            setup: setup.id,
            gh: matches!(setup.auth, Auth::Gh(_)),
            own_app: None,
            endpoints: setup
                .endpoints
                .iter()
                .map(|e| TargetEndpoint {
                    source: e.source,
                    mcp_url: e.transport.mcp_url().map(str::to_string),
                    caps: e.caps,
                })
                .collect(),
        })
    }

    fn one(provider: &str, name_key: &'static str, oauth: &'static OAuth, url: &str) -> Self {
        Self {
            provider: provider.into(),
            name_key,
            setup: providers::OAUTH,
            oauth,
            gh: false,
            own_app: None,
            endpoints: vec![TargetEndpoint {
                source: None,
                mcp_url: Some(url.trim().to_string()),
                caps: CUSTOM_CAPS,
            }],
        }
    }

    /// 사용자가 만든 Slack 앱. `client_id` 는 [`slack::client_id`] 로 확인한 것.
    pub fn slack(client_id: String) -> AppResult<Self> {
        static OAUTH: OAuth = OAuth {
            base_scopes: &[],
            whoami: &[],
            workspace: None,
        };
        let p = providers::provider(slack::PROVIDER)?;
        let setup = p.setup(Some(providers::OWN_APP))?;
        let endpoints = setup.endpoints.iter().map(|e| TargetEndpoint {
            source: e.source,
            mcp_url: None,
            caps: e.caps,
        });
        Ok(Self {
            provider: p.id.into(),
            name_key: p.name_key,
            setup: setup.id,
            oauth: &OAUTH,
            gh: false,
            own_app: Some(client_id),
            endpoints: endpoints.collect(),
        })
    }

    pub fn tting(mcp_url: &str) -> Self {
        Self::one(TTING, TTING_NAME_KEY, &TTING_OAUTH, mcp_url)
    }

    pub fn custom(url: &str) -> AppResult<Self> {
        let bad = || {
            AppError::invalid(format!("invalid MCP url: {url}")).keyed(
                "server.error.invalid_mcp_url",
                "url",
                url,
            )
        };
        let u = url::Url::parse(url.trim()).map_err(|_| bad())?;
        if !(u.scheme() == "https" || (u.scheme() == "http" && providers::loopback(&u)))
            || !u.username().is_empty()
        {
            return Err(bad());
        }
        let known = PROVIDERS
            .iter()
            .filter_map(|p| Self::builtin(p).ok())
            .find(|t| {
                t.endpoints.iter().any(|e| {
                    e.mcp_url.as_deref().map(canonical_resource) == Some(canonical_resource(url))
                })
            });
        Ok(known.unwrap_or_else(|| Self::one(CUSTOM, CUSTOM_NAME_KEY, &CUSTOM_OAUTH, url)))
    }

    /// 인가 서버 · 사람 확인을 묻는 주소.
    pub(crate) fn mcp_url(&self) -> &str {
        self.endpoints
            .iter()
            .find_map(|e| e.mcp_url.as_deref())
            .unwrap_or_default()
    }
}

#[derive(Debug, Default, Clone, Deserialize)]
pub struct Request {
    pub vault: Option<String>,
    /// 다시 연결할 연결의 키.
    pub connection: Option<String>,
    pub name: Option<String>,
    pub note: Option<String>,
    #[serde(flatten)]
    pub start: Start,
    /// 쓰기 동의를 더 받을 계정.
    #[serde(skip)]
    pub consent: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    /// 기본 브라우저로 열 인가 주소.
    Browser { url: String, method: Method },
    /// 사용자가 `verification_uri` 에서 `user_code` 를 넣는다. 끝나면 `changed {scope:'accounts'}`.
    Device {
        user_code: String,
        verification_uri: String,
        method: Method,
    },
    /// 비밀번호 · 주소를 확인하고 저장했다.
    Saved {
        connection: String,
        accounts: Vec<String>,
        identity: String,
        renewed: bool,
    },
}

#[derive(Debug, Default, Deserialize)]
pub struct CallbackQuery {
    pub state: Option<String>,
    pub code: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

/// 토큰을 받은 뒤 계정을 만들 때 필요한 것.
#[derive(Clone)]
pub(crate) struct Grantee {
    pub(crate) target: Target,
    method: Method,
    client_id: String,
    auth: AuthServer,
    pub(crate) scope: String,
    vault: Option<String>,
    connection: Option<String>,
    name: Option<String>,
    note: Option<String>,
    start: Start,
    consent: Option<String>,
}

impl Grantee {
    /// 대기는 대상 하나에 하나다: 다시 잇는 연결, 새 계정이면 서비스(사용자 지정 MCP 는 그 주소).
    fn slot(&self) -> (Option<String>, String, String) {
        (
            self.connection.clone(),
            self.target.provider.clone(),
            canonical_resource(self.target.mcp_url()),
        )
    }
}

struct Pending {
    /// 화면이 취소 · 다시 열기로 가리키는 이름. `state` 와 다른 값이다.
    id: String,
    who: Grantee,
    verifier: String,
    redirect_uri: String,
    /// 브라우저에 연 인가 주소. 다시 열 때 그대로 준다.
    url: String,
    created: Instant,
    started_at: DateTime<Utc>,
}

/// 브라우저에서 마치기를 기다리는 로그인 하나. `state` · `code_verifier` 는 싣지 않는다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendingLogin {
    pub id: String,
    pub provider: String,
    /// 다시 잇는 연결의 키. 새 계정을 더하는 로그인과 tting 로그인은 없다.
    pub connection: Option<String>,
    /// RFC3339
    pub started_at: String,
    /// 이때가 지나면 대기가 사라진다. RFC3339
    pub expires_at: String,
}

#[derive(Debug, Clone)]
pub struct Connected {
    /// 연결 키. tting 로그인은 계정 이름.
    pub connection: String,
    pub accounts: Vec<String>,
    pub provider: String,
    pub name_key: &'static str,
    pub sources: Vec<&'static str>,
    pub identity: Identity,
    /// 새 연결 대신, 같은 계정이 있던 연결의 로그인을 새로 했다.
    pub renewed: bool,
}

/// 기다리던 로그인의 대상. 대상 하나에 대기는 하나다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waited {
    pub provider: String,
    /// 다시 잇던 연결의 키
    pub connection: Option<String>,
    /// 로그인하던 MCP 주소. 사용자 지정 MCP 는 이것으로 가른다.
    pub resource: String,
}

impl Waited {
    pub(crate) fn of(target: &Target, connection: Option<&str>) -> Self {
        Self {
            provider: target.provider.clone(),
            connection: connection.map(str::to_string),
            resource: canonical_resource(target.mcp_url()),
        }
    }
}

pub struct Flows {
    pending: Mutex<HashMap<String, Pending>>,
    /// 브라우저에서 마치지 않아 기다리기를 멈춘 로그인. [`Flows::take_lapsed`] 가 가져간다.
    lapsed: Mutex<Vec<Waited>>,
    ttl: Duration,
}

/// 가져가지 않은 채 쌓아 두는 가장 많은 수.
const LAPSED_KEPT: usize = 32;

/// 로그인이 멈춘 자리를 로그에 남긴다. `state` · `code` · 토큰은 싣지 않는다.
/// `step`: `start`(주소 만들기) · `consent`(동의 화면) · `token`(토큰 교환) · `identity`(사람 확인) · `account`(같은 계정) · `save`(저장) · `device`(gh).
pub(crate) fn stopped(provider: &str, step: &'static str, e: AppError) -> AppError {
    let error = tting_task_manager_scrub::scrubbed_line(&e.to_string(), 300);
    if e.key() == Some(CANCELED) {
        tracing::info!(%provider, %step, "login canceled in the browser");
    } else {
        tracing::warn!(%provider, %step, %error, "login failed");
    }
    e
}

impl Default for Flows {
    fn default() -> Self {
        Self::lasting(PENDING_TTL)
    }
}

impl Pending {
    fn waited(&self) -> Waited {
        Waited::of(&self.who.target, self.who.connection.as_deref())
    }

    fn login(&self, ttl: Duration) -> PendingLogin {
        let rfc3339 = |t: DateTime<Utc>| t.to_rfc3339_opts(SecondsFormat::Millis, true);
        PendingLogin {
            id: self.id.clone(),
            provider: self.who.target.provider.clone(),
            connection: self.who.connection.clone(),
            started_at: rfc3339(self.started_at),
            expires_at: rfc3339(self.started_at + ttl),
        }
    }
}

fn expired() -> AppError {
    AppError::invalid("unknown or expired state")
        .with_key("server.error.oauth_state_invalid", Default::default())
}

/// 인가 서버가 CIMD 를 받아도 문서를 실제로 내지 못하면 인가가 실패한다. 성공은 프로세스 동안, 실패는 잠깐 기억한다.
pub async fn cimd_hosted(http: &dyn Http, url: &str) -> bool {
    if let Some(&(ok, at)) = CIMD_HOSTED.lock().expect("cimd").get(url)
        && (ok || at.elapsed() < CIMD_RETRY)
    {
        return ok;
    }
    let accept = [("Accept".to_string(), "application/json".to_string())];
    let ok = match http.exchange("GET", url, &accept, None).await {
        Ok(r) if r.ok() && r.json().get("client_id").and_then(Value::as_str) == Some(url) => true,
        Ok(r) => {
            tracing::info!(
                url,
                status = r.status,
                "CIMD document not served; trying next method"
            );
            false
        }
        Err(e) => {
            tracing::info!(url, error = %e, "CIMD document unreachable; trying next method");
            false
        }
    };
    CIMD_HOSTED
        .lock()
        .expect("cimd")
        .insert(url.to_string(), (ok, Instant::now()));
    ok
}

/// 늘 청하는 것 + 끝점마다 읽기와 쓰기. 쓰기를 쓸지는 계정마다 앱에서 끈다(TNG-5495).
fn scope_for(t: &Target, auth: &AuthServer) -> String {
    let mut wanted = t.oauth.base_scopes.to_vec();
    for e in &t.endpoints {
        wanted.extend(providers::scopes(e.caps, false));
        wanted.extend(providers::scopes(e.caps, true));
    }
    if wanted.is_empty() {
        return if auth.challenge_scope {
            auth.scopes.join(" ")
        } else {
            String::new()
        };
    }
    if t.endpoints.len() == 1 && !auth.scopes.is_empty() && !auth.challenge_scope {
        wanted.retain(|s| auth.scopes.iter().any(|x| x == s));
    }
    wanted.join(" ")
}

/// 받은 스코프가 `need` 를 다 담는가. Microsoft 는 `https://graph.microsoft.com/` 을 앞에 붙여 돌려주기도 한다.
pub(crate) fn granted(scope: &str, need: &[&str]) -> bool {
    need.iter().all(|n| {
        scope
            .split([' ', ','])
            .any(|s| s.eq_ignore_ascii_case(n) || s.ends_with(&format!("/{n}")))
    })
}

impl Flows {
    /// 대기를 `ttl` 동안만 두는 것. 시험이 짧게 잡는다.
    pub fn lasting(ttl: Duration) -> Self {
        Self {
            pending: Mutex::default(),
            lapsed: Mutex::default(),
            ttl,
        }
    }

    /// 브라우저에서 마치기를 기다리는 시간.
    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    /// 시간이 지난 대기를 지우고 로그에 남긴다. `pending` 을 잠근 채 부른다.
    fn sweep(&self, pending: &mut HashMap<String, Pending>) {
        let ttl = self.ttl;
        let mut gone = Vec::new();
        pending.retain(|_, p| {
            let keep = p.created.elapsed() < ttl;
            if !keep {
                gone.push(p.waited());
            }
            keep
        });
        if gone.is_empty() {
            return;
        }
        let mut lapsed = self.lapsed.lock().expect("lapsed");
        for l in gone {
            tracing::info!(provider = %l.provider, connection = ?l.connection, "login expired: not finished in the browser");
            lapsed.push(l);
        }
        let over = lapsed.len().saturating_sub(LAPSED_KEPT);
        lapsed.drain(..over);
    }

    /// 브라우저에서 마치지 않아 기다리기를 멈춘 로그인. 한 번만 준다.
    pub fn take_lapsed(&self) -> Vec<Waited> {
        self.sweep(&mut self.pending.lock().expect("pending"));
        std::mem::take(&mut *self.lapsed.lock().expect("lapsed"))
    }

    /// 로그인을 시작한다. 시작한 것과 시작하지 못한 것을 로그에 남긴다.
    pub async fn begin(
        &self,
        env: &Env,
        target: Target,
        req: Request,
    ) -> AppResult<(Outcome, Option<GhWait>)> {
        let provider = target.provider.clone();
        let connection = req.connection.clone();
        match self.start(env, target, req).await {
            Ok(out) => {
                let method = match &out.0 {
                    Outcome::Browser { method, .. } | Outcome::Device { method, .. } => {
                        method.as_str()
                    }
                    Outcome::Saved { .. } => "",
                };
                tracing::info!(%provider, ?connection, %method, "login started");
                Ok(out)
            }
            Err(e) => Err(stopped(&provider, "start", e)),
        }
    }

    async fn start(
        &self,
        env: &Env,
        target: Target,
        req: Request,
    ) -> AppResult<(Outcome, Option<GhWait>)> {
        if let Some(key) = &req.connection {
            store::require_connection(&env.cfg, key)?;
        }
        let name = match req.name.as_deref().filter(|n| !n.trim().is_empty()) {
            Some(n) => Some(names::check(&env.cfg, n, req.connection.as_deref())?),
            None => None,
        };
        let note = names::check_note(req.note.as_deref().unwrap_or_default())?;
        let vault = match &req.vault {
            Some(v) if !env.cfg.vaults.contains_key(v) => {
                return Err(AppError::invalid(format!("vault {v}")).keyed(
                    "server.error.vault_not_found",
                    "name",
                    v.as_str(),
                ));
            }
            Some(v) => Some(v.clone()),
            None => env.cfg.default_vault().map(str::to_string),
        };
        let auth = if target.gh {
            AuthServer {
                resource: canonical_resource(target.mcp_url()),
                ..Default::default()
            }
        } else if target.own_app.is_some() {
            slack::auth_server()
        } else {
            discover::discover(env.http.as_ref(), target.mcp_url()).await?
        };
        let mut who = Grantee {
            scope: scope_for(&target, &auth),
            target,
            method: Method::Gh,
            client_id: String::new(),
            auth,
            vault,
            connection: req.connection.clone(),
            name,
            note,
            start: req.start,
            consent: req.consent.clone(),
        };
        if who.target.gh {
            let (o, w) = gh::start(env, who).await?;
            return Ok((o, Some(w)));
        }
        (who.method, who.client_id) = if let Some(id) = who.target.own_app.clone() {
            (Method::MyApp, id)
        } else if who.auth.cimd_supported && cimd_hosted(env.http.as_ref(), &env.cimd_url).await {
            (Method::Cimd, env.cimd_url.clone())
        } else if !providers::dcr_allowed(&who.target.provider, who.target.mcp_url()) {
            return Err(AppError::unavailable("tting: client metadata not accepted")
                .with_key("server.error.tting_unavailable", Default::default()));
        } else if let Some(ep) = who.auth.registration_endpoint.clone() {
            (Method::Dcr, self.dcr_client(env, &who, &ep).await?)
        } else {
            return Err(providers::no_browser_login(who.target.mcp_url()));
        };
        Ok((self.browser(env, who)?, None))
    }

    async fn dcr_client(&self, env: &Env, who: &Grantee, endpoint: &str) -> AppResult<String> {
        let issuer = &who.auth.issuer;
        if let Some(id) = env.clients.dcr(issuer, &env.redirect_uri).await? {
            return Ok(id);
        }
        let id = discover::register(
            env.http.as_ref(),
            who.target.mcp_url(),
            endpoint,
            &env.redirect_uri,
        )
        .await?;
        env.clients
            .put_dcr(&who.target.provider, issuer, &env.redirect_uri, &id)
            .await?;
        Ok(id)
    }

    fn browser(&self, env: &Env, who: Grantee) -> AppResult<Outcome> {
        let state = random_token();
        let verifier = random_token();
        let mut params: Vec<(&str, String)> = vec![
            ("response_type", "code".into()),
            ("client_id", who.client_id.clone()),
            ("redirect_uri", env.redirect_uri.clone()),
            ("state", state.clone()),
            ("code_challenge", pkce_challenge(&verifier)),
            ("code_challenge_method", "S256".into()),
        ];
        if !who.auth.resource.is_empty() {
            params.push(("resource", who.auth.resource.clone()));
        }
        if who.target.own_app.is_some() {
            params.push(("user_scope", who.scope.replace(' ', ",")));
        } else if !who.scope.is_empty() {
            params.push(("scope", who.scope.clone()));
        }
        let mut url = url::Url::parse(&who.auth.authorization_endpoint).map_err(|e| {
            AppError::unavailable(format!(
                "invalid authorization_endpoint {}: {e}",
                who.auth.authorization_endpoint
            ))
        })?;
        url.query_pairs_mut().extend_pairs(params);
        let url = url.to_string();
        let method = who.method;
        let slot = who.slot();
        let mut pending = self.pending.lock().expect("pending");
        // 지난 것과, 같은 대상에서 앞서 시작한 것을 지운다
        self.sweep(&mut pending);
        pending.retain(|_, p| p.who.slot() != slot);
        pending.insert(
            state,
            Pending {
                id: random_token(),
                who,
                verifier,
                redirect_uri: env.redirect_uri.clone(),
                url: url.clone(),
                created: Instant::now(),
                started_at: Utc::now(),
            },
        );
        Ok(Outcome::Browser { url, method })
    }

    /// 브라우저에서 기다리는 로그인. 먼저 시작한 것부터, 지난 것은 지우고 뺀다.
    pub fn waiting(&self) -> Vec<PendingLogin> {
        let mut pending = self.pending.lock().expect("pending");
        self.sweep(&mut pending);
        let mut left: Vec<&Pending> = pending.values().collect();
        left.sort_by_key(|p| p.created);
        left.into_iter().map(|p| p.login(self.ttl)).collect()
    }

    /// 기다리는 로그인의 인가 주소. 새 `state` 를 만들지 않고 처음 연 주소 그대로다.
    pub fn url(&self, id: &str) -> AppResult<String> {
        let pending = self.pending.lock().expect("pending");
        pending
            .values()
            .find(|p| p.id == id && p.created.elapsed() < self.ttl)
            .map(|p| p.url.clone())
            .ok_or_else(expired)
    }

    /// 대기를 지운다. 그 뒤 브라우저에서 마친 콜백은 모르는 `state` 로 끝난다. 지운 것이 있으면 `true`.
    pub fn cancel(&self, id: &str) -> bool {
        let mut pending = self.pending.lock().expect("pending");
        let before = pending.len();
        pending.retain(|_, p| {
            let keep = p.id != id;
            if !keep {
                tracing::info!(provider = %p.who.target.provider, connection = ?p.who.connection, "login canceled in the app");
            }
            keep
        });
        pending.len() < before
    }

    /// `state` 하나에 한 번. 모르는 · 지난 `state` 는 토큰 교환 없이 실패한다.
    fn take(&self, state: Option<&str>) -> AppResult<Pending> {
        let mut pending = self.pending.lock().expect("pending");
        // 기다리던 시간이 지난 뒤에 돌아온 것은 지난 것으로 남기고 받지 않는다
        self.sweep(&mut pending);
        state.and_then(|s| pending.remove(s)).ok_or_else(expired)
    }

    pub async fn finish(&self, env: &Env, q: CallbackQuery) -> AppResult<Connected> {
        self.settle(env, q).await.1
    }

    /// 콜백 하나를 마친다. 앞의 값은 `state` 가 가리킨 진행 중이던 로그인. 모르는 · 지난 `state` 면 없다.
    pub async fn settle(
        &self,
        env: &Env,
        q: CallbackQuery,
    ) -> (Option<Waited>, AppResult<Connected>) {
        match self.take(q.state.as_deref()) {
            Ok(p) => (Some(p.waited()), self.exchange(env, p, q).await),
            Err(e) => {
                // 이 주소는 어느 웹 페이지든 부를 수 있다. 값은 남기지 않고 있었는지만 남긴다
                tracing::warn!(
                    step = %"callback",
                    has_state = q.state.is_some(),
                    has_code = q.code.is_some(),
                    has_error = q.error.is_some(),
                    "login callback matched no waiting login (unknown, used or expired)"
                );
                (None, Err(e))
            }
        }
    }

    async fn exchange(&self, env: &Env, p: Pending, q: CallbackQuery) -> AppResult<Connected> {
        let provider = p.who.target.provider.clone();
        let service = env.service(&p.who.target);
        if let Some(code) = q.error {
            let e = denied(&code, q.error_description.as_deref());
            return Err(stopped(&provider, "consent", e));
        }
        let code = q.code.filter(|c| !c.is_empty()).ok_or_else(|| {
            let e = AppError::invalid("no authorization code")
                .with_key("server.error.oauth_state_invalid", Default::default());
            stopped(&provider, "consent", e)
        })?;
        let mut form = vec![
            ("grant_type".to_string(), "authorization_code".to_string()),
            ("code".into(), code),
            ("redirect_uri".into(), p.redirect_uri.clone()),
            ("client_id".into(), p.who.client_id.clone()),
            ("code_verifier".into(), p.verifier.clone()),
        ];
        if !p.who.auth.resource.is_empty() {
            form.push(("resource".into(), p.who.auth.resource.clone()));
        }
        if p.who.target.provider == TTING {
            form.extend(device::fields(&env.paths.home).await);
        }
        let r = env
            .http
            .exchange(
                "POST",
                &p.who.auth.token_endpoint,
                &[("Accept".into(), "application/json".into())],
                Some(Body::Form(form)),
            )
            .await
            .map_err(|e| stopped(&provider, "token", unreachable(&service, e)))?;
        let v = r.json();
        let Some(grant) = Grant::from_response(&v).filter(|_| r.ok()) else {
            if p.who.method == Method::Dcr && v["error"] == "invalid_client" {
                env.clients.delete_client(&p.who.client_id).await?;
            }
            let e = token_failed(&service, r.status, &v);
            return Err(stopped(&provider, "token", e));
        };
        complete(env, &p.who, grant).await
    }
}

/// 인가 서버에 닿지 못했다. 원인은 그대로 두고 사람에게 보일 문구만 붙인다.
fn unreachable(service: &str, e: AppError) -> AppError {
    match e.key() {
        Some(_) => e,
        None => e.keyed("server.error.oauth_unreachable", "provider", service),
    }
}

/// 인가 서버가 콜백에 실어 보낸 실패. 동의 화면에서 거절한 것(`access_denied`)은 사용자가 취소한 것으로 알린다.
fn denied(code: &str, description: Option<&str>) -> AppError {
    let description = description.map(str::trim).filter(|d| !d.is_empty());
    let why = tting_task_manager_scrub::scrubbed_line(description.unwrap_or(code), 200);
    let e = AppError::forbidden(format!("authorization denied: {why}"));
    match (code, description) {
        ("access_denied", _) => e.with_key(CANCELED, Default::default()),
        (_, Some(_)) => e.keyed("server.error.oauth_denied", "reason", why),
        (_, None) => e.keyed("server.error.oauth_failed_code", "code", why),
    }
}

fn token_failed(service: &str, status: u16, v: &Value) -> AppError {
    let err = v.get("error").and_then(Value::as_str).unwrap_or("?");
    let code = tting_task_manager_scrub::scrubbed_line(err, 80);
    let vars = tting_task_manager_base::vars(&[("provider", service), ("code", &code)]);
    AppError::unavailable(format!("token exchange failed {status}: {code}"))
        .with_key("server.error.oauth_token_failed", vars)
}

/// 토큰 → 사람 확인 → 키 저장소 · config.yml. 같은 사람이면 그 연결의 토큰만 바꾼다. 멈춘 자리는 로그에 남긴다.
pub(crate) async fn complete(env: &Env, who: &Grantee, g: Grant) -> AppResult<Connected> {
    let provider = who.target.provider.as_str();
    let service = env.service(&who.target);
    let http = env.http.as_ref();
    let identity = match who.target.own_app {
        Some(_) => slack::identify(http, &g.access_token).await,
        None => identify(http, &who.target, &service, &g.access_token).await,
    };
    let identity =
        identity.map_err(|e| stopped(provider, "identity", unidentified(&service, e)))?;
    save(env, who, g, identity)
        .await
        .map_err(|e| match e.key() {
            Some("server.error.account_already_connected") => stopped(provider, "account", e),
            _ => stopped(provider, "save", e),
        })
}

/// 로그인한 사람을 묻다가 난 오류. 원인은 그대로 두고 사람에게 보일 문구만 붙인다.
fn unidentified(service: &str, e: AppError) -> AppError {
    match e.key() {
        Some(_) => e,
        None => e.keyed("server.error.identity_unavailable", "provider", service),
    }
}

async fn save(env: &Env, who: &Grantee, g: Grant, identity: Identity) -> AppResult<Connected> {
    let t = &who.target;
    let mut b = TokenBundle {
        token_endpoint: who.auth.token_endpoint.clone(),
        client_id: who.client_id.clone(),
        resource: who.auth.resource.clone(),
        scope: who.scope.clone(),
        method: who.method.as_str().into(),
        provider: t.provider.clone(),
        revocation_endpoint: who.auth.revocation_endpoint.clone(),
        ..Default::default()
    };
    b.apply(g);
    let method = who.method.as_str();
    let done = |connection: String, accounts: Vec<String>| Connected {
        connection,
        accounts,
        provider: t.provider.clone(),
        name_key: t.name_key,
        sources: t.endpoints.iter().filter_map(|e| e.source).collect(),
        identity: identity.clone(),
        renewed: false,
    };
    if t.provider == TTING {
        store::save_bundle(env.secrets.as_ref(), &Owner::account(TTING), &b).await?;
        let ops = store::plain_account_ops(&env.cfg, TTING, TTING, method, t.mcp_url(), &identity);
        tting_task_manager_config::edit_config_file(&env.paths, None, &ops)?;
        return Ok(done(TTING.into(), vec![TTING.into()]));
    }
    let custom_url = (t.provider == CUSTOM).then(|| t.mcp_url());
    let (key, renewed) = store::connection_for(
        &env.cfg,
        &t.provider,
        t.setup,
        custom_url,
        &identity,
        who.connection.as_deref(),
    )?;
    // 브라우저에서 로그인하는 사이에 그 이름이 다른 연결에 쓰였을 수 있다.
    let name = who.name.as_deref().filter(|_| !renewed).map(|n| {
        names::check(&env.cfg, n, who.connection.as_deref())
            .unwrap_or_else(|_| names::unused(&env.cfg, n))
    });
    let note = who.note.as_deref().filter(|_| !renewed);
    let (mut ops, accounts) = store::save_ops(
        &env.cfg,
        &key,
        &Save {
            provider: &t.provider,
            setup: t.setup,
            method,
            username: None,
            identity: &identity,
            vault: who.vault.as_deref(),
            name: name.as_deref(),
            default_name: match custom_url {
                Some(url) => names::unused(&env.cfg, &host_of(url)),
                None => env.default_name(t.name_key, &identity),
            },
            note,
            accounts: t
                .endpoints
                .iter()
                .map(|e| AccountEntry {
                    source: e.source,
                    mcp_url: e.mcp_url.as_deref(),
                    server: None,
                    username: None,
                })
                .collect(),
        },
    );
    for e in &t.endpoints {
        if let Some(src) = e.source
            && let Some(v) = store::oauth_roster_value(src, &identity)
        {
            ops.extend(store::roster_ops(&env.cfg, src, v, &identity));
        }
    }
    for (e, n) in t.endpoints.iter().zip(&accounts) {
        if !who.start.write || granted(&b.scope, &providers::scopes(e.caps, true)) {
            ops.extend(store::start_write(&env.cfg, n, e.caps, who.start));
        }
        ops.extend(store::start_task(&env.cfg, n, e.source, who.start));
    }
    let refused = who.consent.as_ref().is_some_and(|w| {
        let source = env.cfg.accounts.get(w).map(|a| a.source.as_str());
        let caps = t
            .endpoints
            .iter()
            .find(|e| e.source.is_none() || e.source == source);
        let ok = caps.is_some_and(|e| granted(&b.scope, &providers::scopes(e.caps, true)));
        if ok {
            ops.push(EditOp::set(&["accounts", w.as_str(), "write"], true));
        }
        !ok
    });
    let owner = Owner::connection(&key);
    store::save_bundle(env.secrets.as_ref(), &owner, &b).await?;
    env.secrets.delete(&owner.key(store::TOKEN)?).await?;
    tting_task_manager_config::edit_config_file(&env.paths, None, &ops)?;
    if refused {
        return Err(
            AppError::forbidden(format!("{}: write scope not granted", t.provider))
                .with_key("server.error.write_not_granted", Default::default()),
        );
    }
    Ok(Connected {
        renewed,
        ..done(key, accounts)
    })
}

fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| url.to_string())
}

/// 목록에 든 도구 이름을 로그에 다 싣지 않는다 (Linear 는 160개가 넘는다).
const TOOLS_LOGGED: usize = 12;

async fn identify(http: &dyn Http, t: &Target, service: &str, token: &str) -> AppResult<Identity> {
    let mut s = Session::open(http, t.mcp_url(), token).await?;
    let tools = s.tools().await?;
    let listed = |n: &str| tools.iter().any(|x| x == n);
    let ask = |args: &str| serde_json::from_str(args).unwrap_or(json!({}));
    let unknown = |why: String| {
        AppError::unavailable(format!("{}: {why}", t.provider)).keyed(
            "server.error.identity_unavailable",
            "provider",
            service,
        )
    };
    let known = t.oauth.whoami.iter().find(|(n, _)| listed(n));
    let v = match known {
        Some((tool, args)) => s.call(tool, ask(args)).await?,
        None if t.provider == CUSTOM => {
            return Ok(Identity {
                id: canonical_resource(t.mcp_url()),
                label: host_of(t.mcp_url()),
                ..Default::default()
            });
        }
        // 목록에서 뺀 도구도 부르면 답하는 서버가 있다 (Linear). 아는 이름을 차례로 불러 본다
        None => {
            let mut found = None;
            for (tool, args) in t.oauth.whoami {
                if let Ok(v) = s.call(tool, ask(args)).await
                    && parse_identity(&v).is_some()
                {
                    found = Some(v);
                    break;
                }
            }
            found.ok_or_else(|| {
                let shown: Vec<&str> = tools
                    .iter()
                    .take(TOOLS_LOGGED)
                    .map(String::as_str)
                    .collect();
                unknown(format!(
                    "no identity tool among {} tools ({}…)",
                    tools.len(),
                    shown.join(", ")
                ))
            })?
        }
    };
    let Some(mut id) = parse_identity(&v) else {
        return Err(unknown("unreadable identity".into()));
    };
    if v.get("workspace").is_none()
        && let Some(ws_tool) = t.oauth.workspace.filter(|w| listed(w) || known.is_none())
        && let Ok(ws) = s.call(ws_tool, json!({})).await
        && let Some(name) = text(ws.get("workspace").unwrap_or(&ws), "/name")
    {
        let ws_id = text(ws.get("workspace").unwrap_or(&ws), "/id").unwrap_or_default();
        id.id = format!("{ws_id}:{}", id.id);
        id.label = format!("{name} · {}", id.label);
    }
    Ok(id)
}

/// 글자나 숫자. GitHub 의 사용자 id 는 숫자다.
fn text(v: &Value, ptr: &str) -> Option<String> {
    v.pointer(ptr)
        .and_then(|x| match x {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .filter(|s| !s.is_empty())
}

/// `{user:{id,email,name}, workspace:{id,name}}` · 사용자 한 명 · tting `whoami`(`{userId, workspaceId, email?, workspaceName?}`)
/// → `워크스페이스 · 이메일`. tting 처럼 ID 만 오면 이름은 빈 채로 둔다.
pub fn parse_identity(v: &Value) -> Option<Identity> {
    let u = v.get("user").or_else(|| v.get("bot")).unwrap_or(v);
    let ids_only = text(u, "/userId");
    let user = text(u, "/id")
        .or_else(|| text(u, "/account_id"))
        .or_else(|| ids_only.clone())?;
    let email = text(u, "/email");
    let name = text(u, "/name")
        .or_else(|| text(u, "/login"))
        .or_else(|| text(u, "/userName"))
        .or_else(|| text(u, "/fullName"));
    let who = email
        .clone()
        .or_else(|| name.clone())
        .or_else(|| ids_only.map(|_| String::new()))?;
    // Linear 의 새 `GetCurrentUser` 는 워크스페이스를 사람 안에 `organization` 으로 준다
    let ws = v
        .get("workspace")
        .or_else(|| v.get("organization"))
        .or_else(|| u.get("organization"))
        .unwrap_or(&Value::Null);
    let ws_id = text(ws, "/id").or_else(|| text(v, "/workspaceId"));
    let ws_name = text(ws, "/name").or_else(|| text(v, "/workspaceName"));
    let label = match ws_name {
        Some(n) if who.is_empty() => n,
        Some(n) => format!("{n} · {who}"),
        None => who,
    };
    Some(Identity {
        id: ws_id.map_or(user.clone(), |w| format!("{w}:{user}")),
        label,
        email,
        name,
    })
}

/// 인가 서버에 토큰 폐기 요청 (RFC 7009). 실패해도 계정 삭제는 계속한다.
pub async fn revoke(http: &dyn Http, b: &TokenBundle) -> bool {
    if b.provider == slack::PROVIDER {
        return slack::revoke(http, b).await;
    }
    let Some(ep) = b.revocation_endpoint.as_deref() else {
        return false;
    };
    let (token, hint) = match &b.refresh_token {
        Some(r) => (r.clone(), "refresh_token"),
        None => (b.access_token.clone(), "access_token"),
    };
    let form = vec![
        ("token".to_string(), token),
        ("token_type_hint".into(), hint.into()),
        ("client_id".into(), b.client_id.clone()),
    ];
    matches!(http.exchange("POST", ep, &[], Some(Body::Form(form))).await, Ok(r) if r.ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities() {
        let l = parse_identity(&json!({"user": {"id": "u1", "name": "Ada", "email": "ada@acme.test"}, "workspace": {"id": "w1", "name": "Acme"}}))
            .unwrap();
        assert_eq!(l.id, "w1:u1");
        assert_eq!(l.label, "Acme · ada@acme.test");
        let n = parse_identity(&json!({"user": {"id": "u1", "name": "Ada", "email": "ada@acme.test", "organization": {"id": "w1", "name": "Acme", "slug": "acme"}}}))
            .unwrap();
        assert_eq!(n.id, l.id, "새 도구의 모양도 같은 계정으로 읽는다");
        assert_eq!(n.label, l.label);
        let g = parse_identity(&json!({"id": 7, "login": "octo"})).unwrap();
        assert_eq!((g.id.as_str(), g.label.as_str()), ("7", "octo"));
        assert!(parse_identity(&json!({"user": {"email": "a@b.c"}})).is_none());
        assert!(parse_identity(&json!({"id": "7"})).is_none());
        let t = parse_identity(&json!({"userId": "u-1", "workspaceId": "w-1"})).unwrap();
        assert_eq!((t.id.as_str(), t.label.as_str()), ("w-1:u-1", ""));
        let t = parse_identity(&json!({"userId": "u-1", "workspaceId": "w-1", "email": "ada@acme.test", "workspaceName": "Acme"})).unwrap();
        assert_eq!(
            (t.id.as_str(), t.label.as_str()),
            ("w-1:u-1", "Acme · ada@acme.test")
        );
    }

    #[test]
    fn targets() {
        let t = Target::custom("https://mcp.linear.app/mcp/").unwrap();
        assert_eq!(t.provider, "linear");
        assert!(
            Target::custom("https://api.githubcopilot.com/mcp")
                .unwrap()
                .gh
        );
        assert_eq!(
            Target::custom("https://mcp.slack.com/mcp")
                .unwrap()
                .provider,
            CUSTOM,
            "닫힌 서비스의 주소는 서버가 로그인을 받는지 그대로 물어본다"
        );
        let c = Target::custom("https://mcp.example.org/mcp").unwrap();
        assert_eq!(c.provider, CUSTOM);
        assert!(Target::custom("http://evil.example/mcp").is_err());
        assert!(Target::custom("https://u:p@x.example/mcp").is_err());
        assert!(Target::custom("http://127.0.0.1:9/mcp").is_ok());
        assert_eq!(redirect_uri(7990), "http://127.0.0.1:7990/oauth/callback");
    }

    fn builtin(id: &str) -> Target {
        Target::builtin(providers::provider(id).unwrap()).unwrap()
    }

    #[test]
    fn scopes_minimal() {
        let t = builtin("linear");
        let auth = AuthServer {
            scopes: vec!["read".into(), "write".into(), "admin".into()],
            ..Default::default()
        };
        assert_eq!(scope_for(&t, &auth), "read write");
        assert_eq!(scope_for(&builtin("notion"), &auth), "");
        assert!(granted(
            "openid https://graph.microsoft.com/Mail.Read",
            &["Mail.Read"]
        ));
        assert!(!granted("openid Mail.ReadWrite", &["Mail.Read"]));
    }
}
