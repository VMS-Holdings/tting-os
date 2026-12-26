//! 경량 MCP (JSON-RPC 2.0). 외부 SDK 없이 `initialize` · `ping` · `tools/list` · `tools/call` 만.
//!
//! - 모든 도구는 [`ToolRegistry::define`] 로 선언하고, 설명·인자 설명은 스킬 파일
//!   (`## <도구>`, `## <도구>.args.<인자>`)에서 읽는다. 없으면 등록이 실패한다.
//! - 응답은 `content: [{text: 요약}, {text: JSON}]` 2블록만 (`structuredContent` 미사용).
//! - 목록 도구는 `limit` (기본 30, 최대 100).

mod check;
mod client;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod http;
mod remote;
mod transport;

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_skills::Skills;

pub use client::{McpClient, ToolCaller};
pub use http::{FindServer, mcp_router, mcp_router_by};
pub use remote::{
    ACCEPT, PROTOCOL, Session, initialize, mcp_headers, parse_message, sse_data, tool_value,
};
pub use transport::{Body, Exchange, Http, LiveHttp};

const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const LIST_LIMIT_DEFAULT: i64 = 30;
const LIST_LIMIT_MAX: i64 = 100;
/// 읽기 도구 이름 접두사. 읽기 전용 서버(memory)는 이것만 받고, `tools/list` 는 `readOnlyHint` 를 단다.
const READ_ONLY_PREFIXES: [&str; 3] = ["get_", "search_", "list_"];

fn reads(name: &str) -> bool {
    READ_ONLY_PREFIXES.iter().any(|p| name.starts_with(p))
}

#[derive(Debug, Clone)]
pub struct ToolOutput {
    pub summary: String,
    pub result: Value,
}

impl ToolOutput {
    pub fn new(summary: impl Into<String>, result: impl serde::Serialize) -> Self {
        Self {
            summary: summary.into(),
            result: serde_json::to_value(result).unwrap_or(Value::Null),
        }
    }
}

/// 도구 호출 맥락. HTTP 헤더에서 온 세션·Run 정보 등.
#[derive(Debug, Clone, Default)]
pub struct ToolCtx {
    pub session_id: Option<String>,
    pub headers: BTreeMap<String, String>,
}

/// 세션 id 는 `<클라이언트 이름>.<ulid>` 다. 앱을 다시 켜도 누가 부르는지 알 수 있게 이름을 id 에 담는다.
pub(crate) const SESSION_HEADER: &str = "mcp-session-id";
const CLIENT_CHARS: usize = 40;

/// `initialize` 요청이면 이 클라이언트에 줄 세션 id.
pub(crate) fn new_session(msg: &Value) -> Option<String> {
    if msg["method"] != "initialize" {
        return None;
    }
    let name = msg["params"]["clientInfo"]["name"].as_str()?;
    let slug: String = name
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(CLIENT_CHARS)
        .collect();
    (!slug.is_empty()).then(|| format!("{slug}.{}", tting_task_manager_base::ids::new_id()))
}

impl ToolCtx {
    /// 부른 클라이언트가 `initialize` 때 밝힌 이름.
    pub fn client(&self) -> Option<&str> {
        let id = self.headers.get(SESSION_HEADER)?;
        id.rsplit_once('.').map(|(name, _)| name)
    }
}

/// 도구를 부를 때마다 불린다.
pub type CallHook = Arc<dyn Fn(&str, &ToolCtx) + Send + Sync>;
pub type ToolFuture = Pin<Box<dyn Future<Output = AppResult<ToolOutput>> + Send>>;
/// 서버를 어떻게 쓰는지 알리는 글. 연결할 때마다 새로 만든다.
pub type GuideHook = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type ResultHook = Arc<dyn Fn(&mut Value) + Send + Sync>;
pub type ToolHandler = Arc<dyn Fn(Value, ToolCtx) -> ToolFuture + Send + Sync>;

#[derive(Clone)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    /// `readOnlyHint`
    pub read_only: bool,
    pub handler: ToolHandler,
}

/// 인자 선언. 설명은 스킬에서 채운다.
#[derive(Debug, Clone)]
pub struct Arg {
    pub name: &'static str,
    pub schema: Value,
    pub required: bool,
}

pub fn arg(name: &'static str, schema: Value) -> Arg {
    Arg {
        name,
        schema,
        required: false,
    }
}
pub fn req(name: &'static str, schema: Value) -> Arg {
    Arg {
        name,
        schema,
        required: true,
    }
}
pub fn string() -> Value {
    json!({"type": "string"})
}
pub fn integer() -> Value {
    json!({"type": "integer"})
}
pub fn boolean() -> Value {
    json!({"type": "boolean"})
}
pub fn enumeration(values: &[&str]) -> Value {
    json!({"type": "string", "enum": values})
}
pub fn array_of(items: Value) -> Value {
    json!({"type": "array", "items": items})
}
pub fn object() -> Value {
    json!({"type": "object"})
}
pub fn limit_arg() -> Arg {
    arg(
        "limit",
        json!({"type": "integer", "minimum": 1, "maximum": LIST_LIMIT_MAX}),
    )
}

/// `limit` 읽기 (기본 30, 최대 100).
pub fn list_limit(args: &Value) -> i64 {
    args.get("limit")
        .and_then(Value::as_i64)
        .unwrap_or(LIST_LIMIT_DEFAULT)
        .clamp(1, LIST_LIMIT_MAX)
}

pub fn str_arg<'a>(args: &'a Value, name: &str) -> Option<&'a str> {
    args.get(name)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

pub fn require_str<'a>(args: &'a Value, name: &str) -> AppResult<&'a str> {
    str_arg(args, name).ok_or_else(|| AppError::invalid(format!("`{name}` is required")))
}

#[derive(Clone)]
pub struct ToolRegistry {
    server_name: String,
    server_version: String,
    /// 도구 설명이 들어 있는 스킬 id 들 (예: `app-sessions/app-mcp-tools-tasks`). 앞에서부터 찾는다.
    pub skill_ids: Vec<String>,
    read_only: bool,
    tools: Vec<Tool>,
    finish: Option<ResultHook>,
    called: Option<CallHook>,
    guide: Option<GuideHook>,
}

impl ToolRegistry {
    pub fn new(server_name: &str, skill_ids: &[&str]) -> Self {
        Self {
            server_name: server_name.into(),
            server_version: tting_task_manager_base::VERSION.into(),
            skill_ids: skill_ids.iter().map(|s| s.to_string()).collect(),
            read_only: false,
            tools: Vec::new(),
            finish: None,
            called: None,
            guide: None,
        }
    }

    /// 읽기 전용 서버: `get_` · `search_` · `list_` 로 시작하지 않는 도구는 등록 시점에 거부.
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// 도구 결과를 내보내기 전에 한 번 손본다(내부 키 → 사용자가 정한 이름).
    pub fn on_result(mut self, f: ResultHook) -> Self {
        self.finish = Some(f);
        self
    }

    /// 클라이언트가 도구를 부를 때마다 할 일.
    pub fn on_call(mut self, f: CallHook) -> Self {
        self.called = Some(f);
        self
    }

    /// `initialize` 의 `instructions`.
    pub fn guide(mut self, f: GuideHook) -> Self {
        self.guide = Some(f);
        self
    }

    pub fn tools(&self) -> &[Tool] {
        &self.tools
    }

    pub fn names(&self) -> Vec<&str> {
        self.tools.iter().map(|t| t.name.as_str()).collect()
    }

    /// 도구를 선언한다. 설명은 스킬 `## name`, 인자 설명은 `## name.args.<arg>`.
    pub fn define<F, Fut>(
        &mut self,
        skills: &Skills,
        name: &str,
        args: Vec<Arg>,
        f: F,
    ) -> AppResult<()>
    where
        F: Fn(Value, ToolCtx) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = AppResult<ToolOutput>> + Send + 'static,
    {
        let description = self.describe(skills, name)?;
        let mut props = serde_json::Map::new();
        let mut required = Vec::new();
        for a in &args {
            let key = format!("{name}.args.{}", a.name);
            let desc = self.describe(skills, &key)?;
            let mut s = a.schema.clone();
            if let Value::Object(m) = &mut s {
                m.insert("description".into(), Value::String(desc));
            }
            props.insert(a.name.to_string(), s);
            if a.required {
                required.push(Value::String(a.name.to_string()));
            }
        }
        let schema = json!({"type": "object", "properties": props, "required": required, "additionalProperties": false});
        let handler: ToolHandler = Arc::new(move |v, c| Box::pin(f(v, c)));
        self.add(Tool {
            name: name.to_string(),
            description,
            input_schema: schema,
            read_only: reads(name),
            handler,
        })
    }

    /// `define` + 공유 상태. `Rpc::handle` 처럼 호출마다 상태를 복제해 넘긴다.
    pub fn define_with<S, F, Fut>(
        &mut self,
        state: &S,
        skills: &Skills,
        name: &str,
        args: Vec<Arg>,
        f: F,
    ) -> AppResult<()>
    where
        S: Clone + Send + Sync + 'static,
        F: Fn(S, Value, ToolCtx) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = AppResult<ToolOutput>> + Send + 'static,
    {
        let state = state.clone();
        self.define(skills, name, args, move |v, c| f(state.clone(), v, c))
    }

    fn describe(&self, skills: &Skills, key: &str) -> AppResult<String> {
        self.skill_ids
            .iter()
            .find_map(|id| skills.section(id, key))
            .map(str::to_string)
            .ok_or_else(|| {
                AppError::internal(format!(
                    "tool description missing: ## {key} (skills {:?})",
                    self.skill_ids
                ))
            })
    }

    pub fn add(&mut self, tool: Tool) -> AppResult<()> {
        if self.read_only && !reads(&tool.name) {
            return Err(AppError::forbidden(format!(
                "read-only MCP cannot register a write tool: {}",
                tool.name
            )));
        }
        if self.tools.iter().any(|t| t.name == tool.name) {
            return Err(AppError::conflict(format!(
                "duplicate tool name: {}",
                tool.name
            )));
        }
        self.tools.push(tool);
        Ok(())
    }

    /// 다른 레지스트리의 일부 도구를 가져온다 (`/mcp` 가 `/mcp/work` 도구를 같이 노출할 때).
    pub fn extend_from(&mut self, other: &ToolRegistry) -> AppResult<()> {
        for t in &other.tools {
            self.add(t.clone())?;
        }
        Ok(())
    }

    pub fn find(&self, name: &str) -> Option<&Tool> {
        self.tools.iter().find(|t| t.name == name)
    }

    /// 도구를 직접 부른다 (CLI `tting-task-manager api` · 시험용).
    pub async fn call(&self, name: &str, args: Value, ctx: ToolCtx) -> AppResult<ToolOutput> {
        let tool = self
            .find(name)
            .ok_or_else(|| AppError::not_found(format!("tool {name}")))?;
        check::check(&tool.input_schema, &args)
            .map_err(|e| AppError::invalid(format!("bad arguments: {e}")))?;
        let mut out = (tool.handler)(args, ctx).await?;
        if let Some(f) = &self.finish {
            f(&mut out.result);
        }
        Ok(out)
    }

    /// JSON-RPC 메시지 하나(또는 배치)를 처리한다. 알림이면 `None`.
    pub async fn handle(&self, msg: Value, ctx: ToolCtx) -> Option<Value> {
        match msg {
            Value::Array(items) => {
                let mut out = Vec::new();
                for m in items {
                    if let Some(r) = Box::pin(self.handle_one(m, ctx.clone())).await {
                        out.push(r);
                    }
                }
                if out.is_empty() {
                    None
                } else {
                    Some(Value::Array(out))
                }
            }
            m => self.handle_one(m, ctx).await,
        }
    }

    async fn handle_one(&self, msg: Value, ctx: ToolCtx) -> Option<Value> {
        let id = msg.get("id").cloned()?;
        let method = msg
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let result = match method {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(self.list()),
            "tools/call" => Ok(self.call_rpc(&params, ctx).await),
            _ => Err((-32601, format!("method not found: {method}"))),
        };
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err((code, message)) => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
            }
        })
    }

    fn initialize(&self, params: &Value) -> Value {
        let asked = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or(PROTOCOL_VERSIONS[0]);
        let version = PROTOCOL_VERSIONS
            .iter()
            .find(|v| **v == asked)
            .copied()
            .unwrap_or(PROTOCOL_VERSIONS[0]);
        let mut v = json!({
            "protocolVersion": version,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": self.server_name, "version": self.server_version},
        });
        if let Some(text) = self.guide.as_ref().and_then(|f| f()) {
            v["instructions"] = json!(text);
        }
        v
    }

    fn list(&self) -> Value {
        let tools: Vec<Value> = self
            .tools
            .iter()
            .map(|t| {
                let mut v = json!({"name": t.name, "description": t.description, "inputSchema": t.input_schema});
                if t.read_only {
                    v["annotations"] = json!({"readOnlyHint": true});
                }
                v
            })
            .collect();
        json!({"tools": tools})
    }

    async fn call_rpc(&self, params: &Value, ctx: ToolCtx) -> Value {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        if let (Some(f), Some(_)) = (&self.called, self.find(name)) {
            f(name, &ctx);
        }
        match self.call(name, args, ctx).await {
            Ok(out) => json!({
                "content": [
                    {"type": "text", "text": out.summary},
                    {"type": "text", "text": serde_json::to_string(&out.result).unwrap_or_default()},
                ]
            }),
            Err(e) => {
                json!({"content": [{"type": "text", "text": e.to_string()}], "isError": true})
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skills() -> (tempfile::TempDir, Skills) {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("s/t");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("SKILL.md"),
            "## get_x\nX 를 읽는다\n## get_x.args.id\n대상 id\n## put_x\n쓴다\n",
        )
        .unwrap();
        let s = Skills::load(dir.path(), &dir.path().join("none"));
        (dir, s)
    }

    #[tokio::test]
    async fn two_block_response_and_errors() {
        let (_d, s) = skills();
        let mut r = ToolRegistry::new("t", &["s/t"]);
        r.define(&s, "get_x", vec![req("id", string())], |a, _| async move {
            let id = require_str(&a, "id")?.to_string();
            Ok(ToolOutput::new(format!("{id} 읽음"), json!({"id": id})))
        })
        .unwrap();
        let resp = r
            .handle(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_x","arguments":{"id":"a"}}}), ToolCtx::default())
            .await
            .unwrap();
        let content = &resp["result"]["content"];
        assert_eq!(content.as_array().unwrap().len(), 2);
        assert_eq!(content[0]["text"], "a 읽음");
        assert_eq!(
            serde_json::from_str::<Value>(content[1]["text"].as_str().unwrap()).unwrap()["id"],
            "a"
        );

        let err = r
            .handle(json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_x","arguments":{}}}), ToolCtx::default())
            .await
            .unwrap();
        assert_eq!(err["result"]["isError"], true);

        assert!(
            r.handle(
                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                ToolCtx::default()
            )
            .await
            .is_none()
        );
    }

    #[tokio::test]
    async fn a_client_keeps_its_name_in_the_session_id() {
        let hello =
            |name: Value| json!({"method": "initialize", "params": {"clientInfo": {"name": name}}});
        let id = new_session(&hello(json!("claude.ai \u{1F600} app"))).unwrap();
        let ctx = ToolCtx {
            headers: [(SESSION_HEADER.to_string(), id)].into(),
            ..ToolCtx::default()
        };
        assert_eq!(ctx.client(), Some("claude-ai---app"));
        assert_eq!(new_session(&hello(Value::Null)), None);
        assert_eq!(new_session(&json!({"method": "tools/list"})), None);
        assert_eq!(ToolCtx::default().client(), None);

        let (_d, s) = skills();
        let seen: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
        let log = seen.clone();
        let mut r = ToolRegistry::new("t", &["s/t"]).on_call(Arc::new(move |tool, _| {
            log.lock().unwrap().push(tool.into())
        }));
        r.define(&s, "get_x", vec![], |_, _| async {
            Ok(ToolOutput::new("", json!({})))
        })
        .unwrap();
        for name in ["get_x", "nope"] {
            let call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name}});
            r.handle(call, ToolCtx::default()).await.unwrap();
        }
        assert_eq!(*seen.lock().unwrap(), ["get_x"]);
    }

    #[tokio::test]
    async fn define_with_shares_state() {
        let (_d, s) = skills();
        let mut r = ToolRegistry::new("t", &["s/t"]);
        let base = Arc::new(String::from("ctx"));
        r.define_with(
            &base,
            &s,
            "get_x",
            vec![req("id", string())],
            |b, a, _| async move {
                let id = require_str(&a, "id")?;
                Ok(ToolOutput::new(format!("{b}:{id}"), json!({})))
            },
        )
        .unwrap();
        let out = r
            .call("get_x", json!({"id": "a"}), ToolCtx::default())
            .await
            .unwrap();
        assert_eq!(out.summary, "ctx:a");
    }

    #[tokio::test]
    async fn read_tools_are_annotated() {
        let (_d, s) = skills();
        let mut r = ToolRegistry::new("t", &["s/t"]);
        for name in ["get_x", "put_x"] {
            r.define(&s, name, vec![], |_, _| async {
                Ok(ToolOutput::new("", json!({})))
            })
            .unwrap();
        }
        let resp = r
            .handle(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
                ToolCtx::default(),
            )
            .await
            .unwrap();
        let tools = &resp["result"]["tools"];
        assert_eq!(tools[0]["annotations"]["readOnlyHint"], true);
        assert!(tools[1].get("annotations").is_none());
    }

    #[test]
    fn read_only_rejects_write_tools() {
        let (_d, s) = skills();
        let mut r = ToolRegistry::new("m", &["s/t"]).read_only();
        let e = r.define(&s, "put_x", vec![], |_, _| async {
            Ok(ToolOutput::new("", json!({})))
        });
        assert!(matches!(e, Err(AppError::Forbidden(_))));
    }

    #[test]
    fn missing_description_fails() {
        let (_d, s) = skills();
        let mut r = ToolRegistry::new("t", &["s/t"]);
        assert!(
            r.define(&s, "get_y", vec![], |_, _| async {
                Ok(ToolOutput::new("", json!({})))
            })
            .is_err()
        );
        assert!(
            r.define(&s, "get_x", vec![arg("nope", string())], |_, _| async {
                Ok(ToolOutput::new("", json!({})))
            })
            .is_err()
        );
    }

    #[test]
    fn limit_clamps() {
        assert_eq!(list_limit(&json!({})), 30);
        assert_eq!(list_limit(&json!({"limit": 500})), 100);
        assert_eq!(list_limit(&json!({"limit": 0})), 1);
    }
}
