//! 가짜 OAuth 인가 서버 + MCP 서버. 계정 연결 · tting 로그인 시험이 같이 쓴다.
//! 끝점: `/mcp` · well-known 둘 · `/register` · `/oauth/client.json` · `/token` · `/revoke`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};

#[derive(Clone, Copy)]
pub struct Shape {
    /// 401 에 `resource_metadata` 를 싣는가.
    pub challenge: bool,
    /// 그 머리 이름. API Gateway 는 `x-amzn-remapped-www-authenticate` 로 바꿔 싣는다.
    pub challenge_header: &'static str,
    pub metadata: bool,
    pub scopes: &'static [&'static str],
    pub cimd: bool,
    pub cimd_doc: bool,
    /// `tools/call` 이 돌려줄 사용자 JSON. 없으면 Ada · Acme.
    pub whoami: Option<&'static str>,
    /// `tools/list` 에서 `whoami` 를 뺀다. 부르면 답한다 (Linear 가 옛 도구를 이렇게 둔다).
    pub whoami_unlisted: bool,
    /// `whoami` 가 없다. 목록에도 없고 부르면 「없는 도구」 오류다.
    pub whoami_gone: bool,
    /// 코드를 토큰으로 바꿔 주지 않고 400 과 이 오류 코드를 돌려준다.
    pub token_error: Option<&'static str>,
    pub dcr: bool,
    pub dcr_secret: bool,
    /// 등록 주소를 알리지만 403 으로 거절한다.
    pub dcr_refused: bool,
    pub refresh_error: Option<&'static str>,
    pub refresh_delay_ms: u64,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            challenge: true,
            challenge_header: "www-authenticate",
            metadata: true,
            scopes: &["read", "write"],
            cimd: false,
            cimd_doc: false,
            whoami: None,
            whoami_unlisted: false,
            whoami_gone: false,
            token_error: None,
            dcr: true,
            dcr_secret: false,
            dcr_refused: false,
            refresh_error: None,
            refresh_delay_ms: 0,
        }
    }
}

type Tool = Box<dyn Fn(&Value) -> Value + Send + Sync>;

pub struct FakeAuth {
    base: Mutex<String>,
    shape: Mutex<Shape>,
    tools: Vec<(&'static str, Tool)>,
    issued: Mutex<Vec<String>>,
    pub code_exchanges: AtomicUsize,
    pub refreshes: AtomicUsize,
    pub registrations: AtomicUsize,
    pub cimd_gets: AtomicUsize,
    pub token_forms: Mutex<Vec<HashMap<String, String>>>,
    pub revoked: Mutex<Vec<String>>,
}

/// `shape` 으로 띄운 가짜. 도구는 `whoami` · `search` 둘.
pub async fn start(shape: Shape) -> Arc<FakeAuth> {
    FakeAuth::new(shape).serve_with(Router::new()).await
}

impl FakeAuth {
    pub fn new(shape: Shape) -> Self {
        Self {
            base: Mutex::default(),
            shape: Mutex::new(shape),
            tools: Vec::new(),
            issued: Mutex::default(),
            code_exchanges: AtomicUsize::new(0),
            refreshes: AtomicUsize::new(0),
            registrations: AtomicUsize::new(0),
            cimd_gets: AtomicUsize::new(0),
            token_forms: Mutex::default(),
            revoked: Mutex::default(),
        }
    }

    /// MCP 도구를 더한다. 돌려준 값은 글 내용(JSON)으로 싣는다.
    pub fn tool(
        mut self,
        name: &'static str,
        f: impl Fn(&Value) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.tools.push((name, Box::new(f)));
        self
    }

    /// `extra` 경로(같은 호스트의 REST 등)와 함께 띄운다.
    pub async fn serve_with(self, extra: Router) -> Arc<Self> {
        let f = Arc::new(self);
        let r = Router::new()
            .route("/mcp", post(mcp))
            .route("/.well-known/oauth-protected-resource/mcp", get(prm))
            .route("/.well-known/oauth-protected-resource", get(prm))
            .route("/.well-known/oauth-authorization-server", get(asm))
            .route("/register", post(register))
            .route("/oauth/client.json", get(cimd_doc))
            .route("/token", post(token))
            .route("/revoke", post(revoke))
            .with_state(f.clone())
            .merge(extra);
        *f.base.lock().unwrap() = crate::serve(r).await;
        f
    }

    pub fn base(&self) -> String {
        self.base.lock().unwrap().clone()
    }

    pub fn set_shape(&self, shape: Shape) {
        *self.shape.lock().unwrap() = shape;
    }

    /// 이 서버가 내주지 않은 토큰도 받게 한다.
    pub fn accept(&self, token: &str) {
        self.issued.lock().unwrap().push(token.into());
    }

    /// 지금까지 내준 access · refresh 토큰.
    pub fn tokens(&self) -> Vec<String> {
        self.issued.lock().unwrap().clone()
    }

    fn shape(&self) -> Shape {
        *self.shape.lock().unwrap()
    }

    fn issue(&self) -> Value {
        let n = self.issued.lock().unwrap().len();
        let salt = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let (a, r) = (format!("at{n}x{salt}"), format!("rt{n}x{salt}"));
        self.issued.lock().unwrap().extend([a.clone(), r.clone()]);
        json!({"access_token": a, "refresh_token": r, "expires_in": 3600, "token_type": "Bearer"})
    }
}

type S = State<Arc<FakeAuth>>;

async fn mcp(State(f): S, h: HeaderMap, Json(m): Json<Value>) -> Response {
    let bearer = h
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default()
        .to_string();
    let s = f.shape();
    if !f.tokens().contains(&bearer) {
        let mut r = StatusCode::UNAUTHORIZED.into_response();
        if s.challenge {
            let v = format!(
                "Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource/mcp\"",
                f.base()
            );
            r.headers_mut()
                .insert(s.challenge_header, v.parse().unwrap());
        }
        return r;
    }
    let id = m.get("id").cloned().unwrap_or(Value::Null);
    let result = match m["method"].as_str().unwrap_or_default() {
        "initialize" => json!({"protocolVersion": "2025-06-18", "capabilities": {}}),
        "tools/list" => {
            let hidden = s.whoami_unlisted || s.whoami_gone;
            let names = ["whoami", "search"]
                .into_iter()
                .filter(|n| !(hidden && *n == "whoami"))
                .chain(f.tools.iter().map(|(n, _)| *n));
            json!({"tools": names.map(|n| json!({"name": n})).collect::<Vec<_>>()})
        }
        "tools/call" => {
            let params = &m["params"];
            let name = params["name"].as_str().unwrap_or_default();
            let known = name == "whoami" && !s.whoami_gone;
            if (s.whoami_unlisted || s.whoami_gone)
                && !known
                && !f.tools.iter().any(|(n, _)| *n == name)
            {
                let error = json!({"code": -32602, "message": format!("Tool {name} not found")});
                return Json(json!({"jsonrpc": "2.0", "id": id, "error": error})).into_response();
            }
            let v = match f.tools.iter().find(|(n, _)| *n == name) {
                Some((_, tool)) => tool(&params["arguments"]),
                None => match s.whoami {
                    Some(w) => serde_json::from_str(w).unwrap(),
                    None => {
                        json!({"user": {"id": "u1", "email": "ada@acme.test", "name": "Ada"}, "workspace": {"id": "w1", "name": "Acme"}})
                    }
                },
            };
            json!({"content": [{"type": "text", "text": v.to_string()}]})
        }
        _ => return StatusCode::ACCEPTED.into_response(),
    };
    Json(json!({"jsonrpc": "2.0", "id": id, "result": result})).into_response()
}

async fn prm(State(f): S) -> Response {
    let s = f.shape();
    if !s.metadata {
        return StatusCode::NOT_FOUND.into_response();
    }
    Json(json!({"resource": format!("{}/mcp", f.base()), "authorization_servers": [f.base()], "scopes_supported": s.scopes})).into_response()
}

async fn asm(State(f): S) -> Response {
    let s = f.shape();
    if !s.metadata {
        return StatusCode::NOT_FOUND.into_response();
    }
    let b = f.base();
    let mut m = json!({
        "issuer": b,
        "authorization_endpoint": format!("{b}/authorize"),
        "token_endpoint": format!("{b}/token"),
        "revocation_endpoint": format!("{b}/revoke"),
        "code_challenge_methods_supported": ["S256"],
        "client_id_metadata_document_supported": s.cimd,
    });
    if s.dcr {
        m["registration_endpoint"] = json!(format!("{b}/register"));
    }
    Json(m).into_response()
}

async fn cimd_doc(State(f): S) -> Response {
    f.cimd_gets.fetch_add(1, Ordering::SeqCst);
    if !f.shape().cimd_doc {
        return StatusCode::NOT_FOUND.into_response();
    }
    Json(json!({"client_id": format!("{}/oauth/client.json", f.base()), "token_endpoint_auth_method": "none"})).into_response()
}

async fn register(State(f): S, Json(body): Json<Value>) -> Response {
    assert_eq!(body["token_endpoint_auth_method"], "none");
    if f.shape().dcr_refused {
        return StatusCode::FORBIDDEN.into_response();
    }
    let n = f.registrations.fetch_add(1, Ordering::SeqCst) + 1;
    let mut v = json!({"client_id": format!("dyn-{n}")});
    if f.shape().dcr_secret {
        v["client_secret"] = json!(format!("cs-{n}"));
    }
    (StatusCode::CREATED, Json(v)).into_response()
}

async fn token(State(f): S, Form(form): Form<HashMap<String, String>>) -> Response {
    f.token_forms.lock().unwrap().push(form.clone());
    let s = f.shape();
    match form.get("grant_type").map(String::as_str) {
        Some("authorization_code") => {
            f.code_exchanges.fetch_add(1, Ordering::SeqCst);
            assert!(form.contains_key("code_verifier"));
            assert!(form.contains_key("resource"));
            match s.token_error {
                Some(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e}))).into_response(),
                None => Json(f.issue()).into_response(),
            }
        }
        Some("refresh_token") => {
            f.refreshes.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(s.refresh_delay_ms)).await;
            match s.refresh_error {
                Some(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e}))).into_response(),
                None => Json(f.issue()).into_response(),
            }
        }
        _ => StatusCode::BAD_REQUEST.into_response(),
    }
}

async fn revoke(State(f): S, Form(form): Form<HashMap<String, String>>) -> StatusCode {
    f.revoked.lock().unwrap().push(form["token"].clone());
    StatusCode::OK
}
