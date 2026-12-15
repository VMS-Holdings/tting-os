//! 연결 흐름: 서버 찾기 → 클라이언트 고르기 → 인가 주소 · device 코드 → 콜백 · 토큰 교환 → 사람 확인 → 저장.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult, vars};
use tting_os_config::{Config, EditOp, Paths};
use tting_os_mcp::{Body, Http, Session};
use tting_os_secrets::SecretStore;

use crate::clients::ClientCache;
use crate::discover::{self, AuthServer};
use crate::oauth::{Grant, TokenBundle, canonical_resource, pkce_challenge, random_token};
use crate::providers::{
    CUSTOM, CUSTOM_NAME_KEY, McpEndpoint, Method, OAuthOpts, PROVIDERS, Provider, STANDARD,
};
use crate::store::{self, Identity, NewAccount};

pub const CALLBACK_PATH: &str = "/oauth/callback";
/// tting 이 정적 호스팅하는 CIMD 문서 (원본 `apps/oauth/client.json`).
pub const CIMD_URL: &str = "https://os.tting.ai/oauth/client.json";
const PENDING_TTL: Duration = Duration::from_secs(15 * 60);
const CIMD_RETRY: Duration = Duration::from_secs(60);
static CIMD_HOSTED: LazyLock<Mutex<HashMap<String, (bool, Instant)>>> =
    LazyLock::new(Default::default);
/// tting 공용 OAuth 연결은 tting 서버 쪽이 아직 없다. 열리면 서버가 알려 준 값으로 켠다.
pub const TTING_SHARED_AVAILABLE: bool = false;
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const CUSTOM_IDENTITY_TOOLS: [(&str, &str); 4] = [
    ("whoami", "{}"),
    ("get_me", "{}"),
    ("get-self", "{}"),
    ("get_user", r#"{"query":"me"}"#),
];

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
    pub mailbox: Arc<dyn tting_os_mail::Mailbox>,
    pub redirect_uri: String,
    /// 보통 [`CIMD_URL`]. 시험은 로컬 주소를 넣는다.
    pub cimd_url: String,
}

/// 연결할 곳: 정의된 제공자 또는 사용자 지정 MCP 주소.
#[derive(Debug, Clone)]
pub struct Target {
    pub provider: String,
    pub mcp_url: String,
    pub def: Option<&'static Provider>,
}

impl Target {
    pub fn builtin(p: &'static Provider) -> Self {
        Self {
            provider: p.id.into(),
            mcp_url: p.mcp_url.into(),
            def: Some(p),
        }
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
        let loopback = matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
        if !(u.scheme() == "https" || (u.scheme() == "http" && loopback))
            || !u.username().is_empty()
        {
            return Err(bad());
        }
        if let Some(p) = PROVIDERS.iter().find(|p| {
            !p.mcp_url.is_empty() && canonical_resource(p.mcp_url) == canonical_resource(url)
        }) {
            return Ok(Self::builtin(p));
        }
        Ok(Self {
            provider: CUSTOM.into(),
            mcp_url: url.trim().to_string(),
            def: None,
        })
    }

    pub fn source(&self) -> Option<&'static str> {
        self.def.and_then(|p| p.source)
    }

    pub fn opts(&self) -> OAuthOpts {
        self.def.map_or(STANDARD, |p| p.opts)
    }

    pub fn name_key(&self) -> &'static str {
        self.def.map_or(CUSTOM_NAME_KEY, |p| p.name_key)
    }

    fn stem(&self, vault: Option<&str>) -> String {
        match (self.source(), vault) {
            (Some(s), Some(v)) => format!("{v}_{s}"),
            (Some(s), None) => s.to_string(),
            (None, _) => {
                let host = url::Url::parse(&self.mcp_url)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_string))
                    .unwrap_or_default();
                let h: String = host
                    .split('.')
                    .find(|p| !matches!(*p, "mcp" | "api" | "www"))
                    .unwrap_or("custom")
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() {
                            c.to_ascii_lowercase()
                        } else {
                            '_'
                        }
                    })
                    .collect();
                format!("mcp_{h}")
            }
        }
    }
}

#[derive(Debug, Default, Clone, Deserialize)]
pub struct Request {
    pub method: Option<Method>,
    pub vault: Option<String>,
    /// 다시 연결 · 추가 동의할 계정.
    pub account: Option<String>,
    #[serde(skip)]
    pub write: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    /// 기본 브라우저로 열 인가 주소.
    Browser { url: String, method: Method },
    /// RFC 8628: 사용자가 `verification_uri` 에서 `user_code` 를 넣는다. 끝나면 `changed {scope:'accounts'}`.
    Device {
        user_code: String,
        verification_uri: String,
        expires_in: u64,
        method: Method,
    },
    /// 자동으로 되는 방식이 없다. 화면이 `options` 첫 번째(내 앱 등록 · API 키) 화면으로 간다.
    Manual {
        provider: String,
        options: Vec<Method>,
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
struct Grantee {
    target: Target,
    method: Method,
    client_id: String,
    auth: AuthServer,
    scope: String,
    vault: Option<String>,
    account: Option<String>,
    write: bool,
}

struct Pending {
    who: Grantee,
    verifier: String,
    redirect_uri: String,
    created: Instant,
}

/// device flow 를 기다리는 일. [`poll_device`] 로 넘긴다.
pub struct DeviceWait {
    who: Grantee,
    device_code: String,
    interval: Duration,
    deadline: Instant,
}

#[derive(Debug, Clone)]
pub struct Connected {
    pub account: String,
    pub provider: String,
    pub name_key: &'static str,
    pub source: Option<&'static str>,
    pub identity: Identity,
}

#[derive(Default)]
pub struct Flows {
    pending: Mutex<HashMap<String, Pending>>,
}

fn method_unavailable(t: &Target, m: Method) -> AppError {
    AppError::invalid(format!(
        "{} is not available for {}",
        m.as_str(),
        t.provider
    ))
    .with_key(
        "server.error.oauth_method_unavailable",
        vars(&[("method", m.as_str()), ("provider", &t.provider)]),
    )
}

/// 공용 연결은 tting 서버가 시크릿을 들고 대신 교환한다. 서버 쪽이 열리기 전에는 늘 없음.
fn tting_shared_client(def: Option<&Provider>, cfg: &Config) -> Option<String> {
    if !TTING_SHARED_AVAILABLE || !cfg.tting.shared_oauth || !def.is_some_and(|p| p.tting_shared) {
        return None;
    }
    None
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

fn scope_for(t: &Target, auth: &AuthServer, write: bool) -> String {
    let mut wanted: Vec<&str> = t.def.map(|p| p.read_scopes.to_vec()).unwrap_or_default();
    if write {
        wanted.extend(t.def.map(|p| p.write_scopes.to_vec()).unwrap_or_default());
    }
    if wanted.is_empty() {
        return if auth.challenge_scope {
            auth.scopes.join(" ")
        } else {
            String::new()
        };
    }
    let one_server = t.def.is_none_or(|p| p.opts.also.is_empty());
    if one_server && !auth.scopes.is_empty() && !auth.challenge_scope {
        wanted.retain(|s| auth.scopes.iter().any(|x| x == s));
    }
    wanted.join(" ")
}

impl Flows {
    pub async fn begin(
        &self,
        env: &Env,
        target: Target,
        req: Request,
    ) -> AppResult<(Outcome, Option<DeviceWait>)> {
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
        let manual = |options: Vec<Method>| {
            Ok((
                Outcome::Manual {
                    provider: target.provider.clone(),
                    options,
                },
                None,
            ))
        };
        if req.method == Some(Method::ApiKey) {
            return manual(vec![Method::ApiKey]);
        }
        let fixed = target.opts().auth_server;
        let auth = match fixed {
            Some(a) => Ok(AuthServer {
                issuer: a.issuer.into(),
                authorization_endpoint: a.authorization_endpoint.into(),
                token_endpoint: a.token_endpoint.into(),
                ..Default::default()
            }),
            None => discover::discover(env.http.as_ref(), &target.mcp_url).await,
        };
        let auth = match auth {
            Ok(a) => a,
            Err(e) if e.key() == Some("server.error.oauth_not_supported") => {
                return match req.method {
                    None | Some(Method::MyApp) => manual(vec![Method::MyApp, Method::ApiKey]),
                    Some(m) => Err(method_unavailable(&target, m)),
                };
            }
            Err(e) => return Err(e),
        };
        let my_app = env.clients.my_app(&target.provider).await?;
        let def = target.def;
        let prereg = def.and_then(|p| p.preregistered_client_id);
        let mut who = Grantee {
            scope: scope_for(&target, &auth, req.write),
            target: target.clone(),
            method: Method::ApiKey,
            client_id: String::new(),
            auth,
            vault,
            account: req.account.clone(),
            write: req.write,
        };
        for m in Method::ORDER {
            if req.method.is_some_and(|x| x != m) {
                continue;
            }
            let client = match m {
                Method::Preregistered => prereg.map(str::to_string),
                Method::Cimd => (who.auth.cimd_supported
                    && cimd_hosted(env.http.as_ref(), &env.cimd_url).await)
                    .then(|| env.cimd_url.clone()),
                Method::Dcr => match who.auth.registration_endpoint.clone() {
                    Some(ep) => Some(self.dcr_client(env, &who, &ep).await?),
                    None => None,
                },
                Method::TtingShared => tting_shared_client(def, &env.cfg),
                Method::Device => {
                    let endpoint = who.auth.device_authorization_endpoint.clone().or_else(|| {
                        def.and_then(|p| p.device_flow)
                            .map(|d| d.device_authorization_endpoint.to_string())
                    });
                    if let (Some(id), Some(ep)) = (prereg, endpoint) {
                        who.method = m;
                        who.client_id = id.to_string();
                        let (o, w) = start_device(env, who, &ep).await?;
                        return Ok((o, Some(w)));
                    }
                    None
                }
                Method::MyApp => my_app.clone(),
                Method::ApiKey => None,
            };
            if let Some(id) = client {
                who.method = m;
                who.client_id = id;
                return Ok((self.browser(env, who)?, None));
            }
        }
        match req.method {
            Some(m) if m != Method::MyApp => Err(method_unavailable(&target, m)),
            _ => manual(vec![Method::MyApp, Method::ApiKey]),
        }
    }

    async fn dcr_client(&self, env: &Env, who: &Grantee, endpoint: &str) -> AppResult<String> {
        let issuer = &who.auth.issuer;
        if let Some(id) = env.clients.dcr(issuer, &env.redirect_uri).await? {
            return Ok(id);
        }
        let id = discover::register(env.http.as_ref(), endpoint, &env.redirect_uri).await?;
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
        let opts = who.target.opts();
        if opts.resource {
            params.push(("resource", who.auth.resource.clone()));
        }
        params.extend(opts.auth_params.iter().map(|(k, v)| (*k, v.to_string())));
        if !who.scope.is_empty() {
            params.push(("scope", who.scope.clone()));
        }
        let mut url = url::Url::parse(&who.auth.authorization_endpoint).map_err(|e| {
            AppError::unavailable(format!(
                "invalid authorization_endpoint {}: {e}",
                who.auth.authorization_endpoint
            ))
        })?;
        url.query_pairs_mut().extend_pairs(params);
        let method = who.method;
        let mut pending = self.pending.lock().expect("pending");
        pending.retain(|_, p| p.created.elapsed() < PENDING_TTL);
        pending.insert(
            state,
            Pending {
                who,
                verifier,
                redirect_uri: env.redirect_uri.clone(),
                created: Instant::now(),
            },
        );
        Ok(Outcome::Browser {
            url: url.to_string(),
            method,
        })
    }

    /// `state` 하나에 한 번. 모르는 · 지난 `state` 는 토큰 교환 없이 실패한다.
    fn take(&self, state: Option<&str>) -> AppResult<Pending> {
        state
            .and_then(|s| self.pending.lock().expect("pending").remove(s))
            .filter(|p| p.created.elapsed() < PENDING_TTL)
            .ok_or_else(|| {
                AppError::invalid("unknown or expired state")
                    .with_key("server.error.oauth_state_invalid", Default::default())
            })
    }

    pub async fn finish(&self, env: &Env, q: CallbackQuery) -> AppResult<Connected> {
        let p = self.take(q.state.as_deref())?;
        if let Some(e) = q.error {
            let why = tting_os_scrub::scrubbed_line(&q.error_description.unwrap_or(e), 200);
            return Err(
                AppError::forbidden(format!("authorization denied: {why}")).keyed(
                    "server.error.oauth_denied",
                    "reason",
                    why,
                ),
            );
        }
        let code = q.code.filter(|c| !c.is_empty()).ok_or_else(|| {
            AppError::invalid("no authorization code")
                .with_key("server.error.oauth_state_invalid", Default::default())
        })?;
        let mut form = vec![
            ("grant_type".to_string(), "authorization_code".to_string()),
            ("code".into(), code),
            ("redirect_uri".into(), p.redirect_uri.clone()),
            ("client_id".into(), p.who.client_id.clone()),
            ("code_verifier".into(), p.verifier.clone()),
        ];
        if p.who.target.opts().resource {
            form.push(("resource".into(), p.who.auth.resource.clone()));
        }
        if p.who.method == Method::MyApp
            && let Some(s) = env
                .secrets
                .get(&store::client_secret_key(&p.who.target.provider)?)
                .await?
        {
            form.push(("client_secret".into(), s.expose().to_string()));
        }
        let r = env
            .http
            .exchange(
                "POST",
                &p.who.auth.token_endpoint,
                &[("Accept".into(), "application/json".into())],
                Some(Body::Form(form)),
            )
            .await?;
        let v = r.json();
        let Some(grant) = Grant::from_response(&v).filter(|_| r.ok()) else {
            if p.who.method == Method::Dcr && v["error"] == "invalid_client" {
                env.clients.delete_client(&p.who.client_id).await?;
            }
            return Err(token_failed(&p.who.target, r.status, &v));
        };
        complete(env, &p.who, grant).await
    }
}

fn token_failed(t: &Target, status: u16, v: &Value) -> AppError {
    let err = v.get("error").and_then(Value::as_str).unwrap_or("?");
    AppError::unavailable(format!(
        "token exchange failed {status}: {}",
        tting_os_scrub::scrubbed_line(err, 80)
    ))
    .keyed(
        "server.error.oauth_token_failed",
        "provider",
        t.provider.clone(),
    )
}

async fn start_device(env: &Env, who: Grantee, endpoint: &str) -> AppResult<(Outcome, DeviceWait)> {
    let mut form = vec![("client_id".to_string(), who.client_id.clone())];
    if !who.scope.is_empty() {
        form.push(("scope".into(), who.scope.clone()));
    }
    form.push(("resource".into(), who.auth.resource.clone()));
    let r = env
        .http
        .exchange(
            "POST",
            endpoint,
            &[("Accept".into(), "application/json".into())],
            Some(Body::Form(form)),
        )
        .await?;
    let v = r.json();
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let (Some(device_code), Some(user_code)) = (s("device_code"), s("user_code")) else {
        return Err(token_failed(&who.target, r.status, &v));
    };
    let verification_uri = s("verification_uri_complete")
        .or_else(|| s("verification_uri"))
        .unwrap_or_default();
    let expires_in = v.get("expires_in").and_then(Value::as_u64).unwrap_or(900);
    let interval = v.get("interval").and_then(Value::as_u64).unwrap_or(5);
    Ok((
        Outcome::Device {
            user_code,
            verification_uri,
            expires_in,
            method: Method::Device,
        },
        DeviceWait {
            who,
            device_code,
            interval: Duration::from_secs(interval),
            deadline: Instant::now() + Duration::from_secs(expires_in),
        },
    ))
}

/// device flow 토큰을 기다린다 (`authorization_pending` · `slow_down`).
pub async fn poll_device(env: &Env, mut w: DeviceWait) -> AppResult<Connected> {
    let token_endpoint = if w.who.auth.token_endpoint.is_empty() {
        w.who
            .target
            .def
            .and_then(|p| p.device_flow)
            .map(|d| d.token_endpoint.to_string())
            .unwrap_or_default()
    } else {
        w.who.auth.token_endpoint.clone()
    };
    while Instant::now() < w.deadline {
        tokio::time::sleep(w.interval).await;
        let form = vec![
            ("grant_type".to_string(), DEVICE_GRANT.to_string()),
            ("device_code".into(), w.device_code.clone()),
            ("client_id".into(), w.who.client_id.clone()),
            ("resource".into(), w.who.auth.resource.clone()),
        ];
        let r = env
            .http
            .exchange(
                "POST",
                &token_endpoint,
                &[("Accept".into(), "application/json".into())],
                Some(Body::Form(form)),
            )
            .await?;
        let v = r.json();
        if let Some(g) = Grant::from_response(&v).filter(|_| r.ok()) {
            return complete(env, &w.who, g).await;
        }
        match v.get("error").and_then(Value::as_str) {
            Some("authorization_pending") => {}
            Some("slow_down") => w.interval += Duration::from_secs(5),
            _ => return Err(token_failed(&w.who.target, r.status, &v)),
        }
    }
    Err(AppError::invalid("device code expired")
        .with_key("server.error.oauth_state_invalid", Default::default()))
}

/// 토큰 → 사람 확인 → 키 저장소 · config.yml. 같은 사람이면 그 계정 토큰만 바꾼다.
async fn complete(env: &Env, who: &Grantee, g: Grant) -> AppResult<Connected> {
    let t = &who.target;
    let opts = t.opts();
    let identity = match opts.userinfo {
        Some(url) => userinfo(env.http.as_ref(), t, url, &g.access_token).await?,
        None => identify(env.http.as_ref(), t, &g.access_token).await?,
    };
    let group = who
        .account
        .as_deref()
        .map(|a| store::login_group(&env.cfg, a))
        .unwrap_or_default();
    let in_group = |source: Option<&str>| {
        group
            .iter()
            .find(|n| env.cfg.accounts.get(*n).map(|a| Some(a.source.as_str())) == Some(source))
            .cloned()
    };
    let found = in_group(t.source())
        .or_else(|| who.account.clone().filter(|_| opts.also.is_empty()))
        .or_else(|| {
            store::existing_account(&env.cfg, &t.provider, t.source(), &t.mcp_url, &identity.id)
        });
    let name = found.unwrap_or_else(|| {
        store::new_account_name(&env.cfg, &t.stem(who.vault.as_deref()), &identity)
    });
    let mut b = TokenBundle {
        token_endpoint: who.auth.token_endpoint.clone(),
        client_id: who.client_id.clone(),
        resource: if opts.resource {
            who.auth.resource.clone()
        } else {
            String::new()
        },
        scope: who.scope.clone(),
        method: who.method.as_str().into(),
        provider: t.provider.clone(),
        revocation_endpoint: who.auth.revocation_endpoint.clone(),
        write: who.write,
        ..Default::default()
    };
    if let Some(old) = store::load_bundle(env.secrets.as_ref(), &name).await? {
        b.write = who.write || old.write;
    }
    b.apply(g);
    let mut members = vec![(name.clone(), t.source(), t.mcp_url.clone())];
    for ep in opts.also {
        let sibling = in_group(Some(ep.source))
            .or_else(|| {
                store::existing_account(
                    &env.cfg,
                    &t.provider,
                    Some(ep.source),
                    ep.mcp_url,
                    &identity.id,
                )
            })
            .unwrap_or_else(|| {
                store::new_account_name(&env.cfg, &stem(ep, who.vault.as_deref()), &identity)
            });
        members.push((sibling, Some(ep.source), ep.mcp_url.to_string()));
    }
    let mut ops = Vec::new();
    let mut known = env.cfg.accounts.keys().cloned().collect::<Vec<_>>();
    for (n, source, url) in &members {
        store::save_bundle(env.secrets.as_ref(), n, &b).await?;
        if !known.contains(n) {
            let new = NewAccount {
                source: *source,
                provider: &t.provider,
                method: who.method.as_str(),
                mcp_url: url,
                vault: who.vault.as_deref(),
                identity: &identity,
            };
            ops.extend(store::add_account_ops_after(&known, n, &new));
            known.push(n.clone());
            if let Some(src) = *source
                && let Some(v) = store::oauth_roster_value(src, &identity)
            {
                ops.extend(store::roster_ops(&env.cfg, src, v, &identity));
            }
        } else if store::identity_of(&env.cfg.accounts[n])
            != (Some(identity.id.clone()), Some(identity.label.clone()))
        {
            ops.push(store::identity_op(n, &identity));
        }
        if members.len() > 1 {
            ops.push(EditOp::set(
                &["accounts", n.as_str(), "login"],
                name.as_str(),
            ));
        }
    }
    if !ops.is_empty() {
        tting_os_config::edit_config_file(&env.paths, None, &ops)?;
    }
    Ok(Connected {
        account: name,
        provider: t.provider.clone(),
        name_key: t.name_key(),
        source: t.source(),
        identity,
    })
}

fn stem(ep: &McpEndpoint, vault: Option<&str>) -> String {
    match vault {
        Some(v) => format!("{v}_{}", ep.source),
        None => ep.source.to_string(),
    }
}

/// OpenID Connect userinfo (`sub` · `email` · `name`).
async fn userinfo(http: &dyn Http, t: &Target, url: &str, token: &str) -> AppResult<Identity> {
    let unreadable = || {
        AppError::unavailable(format!("{}: unreadable identity", t.provider)).keyed(
            "server.error.identity_unavailable",
            "provider",
            t.provider.clone(),
        )
    };
    let v = http
        .request(
            "GET",
            url,
            &[("Authorization".into(), format!("Bearer {token}"))],
            None,
        )
        .await?;
    let id = text(&v, "/sub").ok_or_else(unreadable)?;
    let email = text(&v, "/email").map(|e| e.to_ascii_lowercase());
    let name = text(&v, "/name");
    Ok(Identity {
        label: email
            .clone()
            .or_else(|| name.clone())
            .unwrap_or_else(|| id.clone()),
        id,
        email,
        name,
    })
}

async fn identify(http: &dyn Http, t: &Target, token: &str) -> AppResult<Identity> {
    let mut s = Session::open(http, &t.mcp_url, token).await?;
    let tools = s.tools().await?;
    let candidates: &[(&str, &str)] = match t.def {
        Some(p) => p.identity_tools,
        None => &CUSTOM_IDENTITY_TOOLS,
    };
    let fallback = || {
        let host = url::Url::parse(&t.mcp_url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_else(|| t.mcp_url.clone());
        Identity {
            id: canonical_resource(&t.mcp_url),
            label: host,
            ..Default::default()
        }
    };
    let Some((tool, args)) = candidates
        .iter()
        .find(|(n, _)| tools.iter().any(|x| x == n))
    else {
        if t.def.is_some_and(|p| !p.identity_tools.is_empty()) {
            return Err(AppError::unavailable(format!(
                "{}: no identity tool among {}",
                t.provider,
                tools.join(", ")
            ))
            .keyed(
                "server.error.identity_unavailable",
                "provider",
                t.provider.clone(),
            ));
        }
        return Ok(fallback());
    };
    let v = s
        .call(tool, serde_json::from_str(args).unwrap_or(json!({})))
        .await?;
    let Some(mut id) = parse_identity(&v) else {
        return Err(
            AppError::unavailable(format!("{}: unreadable identity", t.provider)).keyed(
                "server.error.identity_unavailable",
                "provider",
                t.provider.clone(),
            ),
        );
    };
    if v.get("workspace").is_none()
        && let Some(ws_tool) = t
            .def
            .and_then(|p| p.workspace_tool)
            .filter(|w| tools.iter().any(|x| x == w))
        && let Ok(ws) = s.call(ws_tool, json!({})).await
        && let Some(name) = text(ws.get("workspace").unwrap_or(&ws), "/name")
    {
        let ws_id = text(ws.get("workspace").unwrap_or(&ws), "/id").unwrap_or_default();
        id.id = format!("{ws_id}:{}", id.id);
        id.label = format!("{name} · {}", id.label);
    }
    Ok(id)
}

fn text(v: &Value, ptr: &str) -> Option<String> {
    v.pointer(ptr)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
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
        .or_else(|| text(u, "/userName"));
    let who = email
        .clone()
        .or_else(|| name.clone())
        .or_else(|| ids_only.map(|_| String::new()))?;
    let ws = v
        .get("workspace")
        .or_else(|| v.get("organization"))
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
        let g = parse_identity(&json!({"id": "7", "login": "octo"})).unwrap();
        assert_eq!(g.label, "octo");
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
        let c = Target::custom("https://mcp.example.org/mcp").unwrap();
        assert_eq!(c.provider, CUSTOM);
        assert_eq!(c.stem(Some("work")), "mcp_example");
        assert!(Target::custom("http://evil.example/mcp").is_err());
        assert!(Target::custom("https://u:p@x.example/mcp").is_err());
        assert!(Target::custom("http://127.0.0.1:9/mcp").is_ok());
        assert_eq!(redirect_uri(7990), "http://127.0.0.1:7990/oauth/callback");
    }

    #[test]
    fn scopes_minimal() {
        let t = Target::builtin(crate::providers::provider("linear").unwrap());
        let auth = AuthServer {
            scopes: vec!["read".into(), "write".into(), "admin".into()],
            ..Default::default()
        };
        assert_eq!(scope_for(&t, &auth, false), "read");
        assert_eq!(scope_for(&t, &auth, true), "read write");
        let n = Target::builtin(crate::providers::provider("notion").unwrap());
        assert_eq!(scope_for(&n, &auth, false), "");
    }
}
