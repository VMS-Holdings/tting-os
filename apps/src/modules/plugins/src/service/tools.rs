//! 플러그인이 `activate` 의 `tools` 로 선언한 도구를 `/mcp/plugins/<id>` 로 낸다.
//! 승인이 필요한 호출은 사람이 카드에서 허용한 것과 똑같은 것만 한 번 넘긴다.

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{Tool, ToolCtx, ToolOutput, ToolRegistry};
use tting_task_manager_runtime::{
    Approved, Ask, Card, CardFuture, PluginServer, PluginTool, PluginTools,
};

use super::{CALL_TIMEOUT, Instance, PluginService, not_running};

/// Antigravity 는 서버 하나에 도구가 100개를 넘으면 받지 않는다.
const MAX_TOOLS: usize = 100;
const NAME_CHARS: usize = 64;
const CARD_TIMEOUT: Duration = Duration::from_secs(20);
const APPROVED_FOR: Duration = Duration::from_secs(5 * 60);
const MAX_ROWS: usize = 12;
const ROW_CHARS: usize = 1500;

#[derive(Default)]
pub(super) struct ToolTable {
    servers: std::sync::RwLock<BTreeMap<String, (PluginServer, Arc<ToolRegistry>)>>,
    approved: std::sync::Mutex<Vec<(Instant, Approved)>>,
}

impl ToolTable {
    fn asks(&self, id: &str, tool: &str, args: &Value) -> bool {
        let all = self.servers.read().expect("plugin tools");
        all.get(id)
            .and_then(|(s, _)| s.tools.iter().find(|t| t.name == tool))
            .is_some_and(|t| t.ask.wants(args))
    }

    /// 허용한 호출이면 그때의 `stamp`. 한 번 쓰면 없어진다.
    fn take(&self, session: &str, id: &str, tool: &str, args: &Value) -> Option<Value> {
        let mut all = self.approved.lock().expect("approved calls");
        all.retain(|(at, _)| at.elapsed() < APPROVED_FOR);
        let i = all.iter().position(|(_, a)| {
            a.session == session && a.plugin == id && a.tool == tool && a.args == *args
        })?;
        Some(all.remove(i).1.stamp)
    }
}

fn declared(v: &Value) -> Option<(PluginTool, String, Value)> {
    let name = v["name"].as_str()?;
    let ok = name.len() <= NAME_CHARS
        && !name.contains("__")
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    let about = v["description"].as_str().filter(|d| !d.trim().is_empty())?;
    let schema = v["inputSchema"]["type"] == "object";
    let ask = match &v["ask"] {
        Value::Null | Value::Bool(false) => Ask::Never,
        Value::Bool(true) => Ask::Always,
        Value::Array(a) => Ask::On(a.iter().filter_map(Value::as_str).map(Into::into).collect()),
        _ => return None,
    };
    let tool = PluginTool {
        name: name.to_string(),
        read_only: v["annotations"]["readOnlyHint"] == true,
        ask,
    };
    (ok && !name.is_empty() && schema).then(|| (tool, about.to_string(), v["inputSchema"].clone()))
}

impl PluginService {
    /// 켜질 때마다 부른다. 도구를 내지 않는 플러그인은 표에 없다.
    pub(super) fn put_tools(&self, inst: &Instance) {
        let id = inst.manifest.id.clone();
        let msgs = self.messages(inst);
        let mut server = PluginServer {
            id: id.clone(),
            version: inst.manifest.version.clone(),
            name: msgs.text(&inst.manifest.name),
            about: msgs.text(inst.manifest.description.as_deref().unwrap_or_default()),
            tools: vec![],
        };
        let mut reg = ToolRegistry::new(&server.server_name(), &[]);
        for v in inst.tools.iter().take(MAX_TOOLS) {
            let Some((tool, description, input_schema)) = declared(v) else {
                tracing::warn!(plugin = %id, tool = %v["name"], "plugin tool left out: not a valid declaration");
                continue;
            };
            let (me, of, name) = (self.me.clone(), id.clone(), tool.name.clone());
            let added = reg.add(Tool {
                name: tool.name.clone(),
                description,
                input_schema,
                read_only: tool.read_only,
                handler: Arc::new(move |args, ctx| {
                    Box::pin(run(me.clone(), of.clone(), name.clone(), args, ctx))
                }),
            });
            match added {
                Ok(()) => server.tools.push(tool),
                Err(e) => tracing::warn!(plugin = %id, error = %e, "plugin tool left out"),
            }
        }
        if inst.tools.len() > MAX_TOOLS {
            tracing::warn!(plugin = %id, count = inst.tools.len(), "plugin tools over the limit left out");
        }
        let mut all = self.tools.servers.write().expect("plugin tools");
        if server.tools.is_empty() {
            all.remove(&id);
        } else {
            all.insert(id, (server, Arc::new(reg)));
        }
    }

    pub(super) fn drop_tools(&self, id: &str) {
        self.tools.servers.write().expect("plugin tools").remove(id);
    }

    pub fn tool_server(&self, id: &str) -> Option<Arc<ToolRegistry>> {
        let all = self.tools.servers.read().expect("plugin tools");
        all.get(id).map(|(_, r)| r.clone())
    }

    async fn run_tool(
        &self,
        id: &str,
        tool: &str,
        args: Value,
        session: &str,
    ) -> AppResult<ToolOutput> {
        let mut p = json!({"name": tool, "args": args});
        if self.tools.asks(id, tool, &args) {
            let Some(stamp) = self.tools.take(session, id, tool, &args) else {
                // 할 수 없는 일이면 허용을 받기 전에 까닭부터 알린다
                self.card_of(id, tool, &args).await?;
                return Err(AppError::forbidden(
                    "this needs the user's approval on a card, and only conversations and Runs inside the app can show one",
                ));
            };
            p["stamp"] = stamp;
        }
        let mut v = self.request(id, "tool", p, CALL_TIMEOUT).await?;
        self.hand_over(id, &mut v, self.downloads()).await?;
        let summary = v["summary"].as_str().unwrap_or_default();
        Ok(ToolOutput::new(summary, &v["result"]))
    }

    async fn card_of(&self, id: &str, tool: &str, args: &Value) -> AppResult<Card> {
        let p = json!({"name": tool, "args": args, "lang": self.lang()});
        let v = self.request(id, "tool_card", p, CARD_TIMEOUT).await?;
        let mut card: Card = serde_json::from_value(v)
            .map_err(|e| AppError::internal(format!("plugin {id} tool_card: {e}")))?;
        card.rows.truncate(MAX_ROWS);
        for r in &mut card.rows {
            r.value = tting_task_manager_base::text::clip(&r.value, ROW_CHARS);
        }
        let all = self.tools.servers.read().expect("plugin tools");
        card.from = all.get(id).map(|(s, _)| s.name.clone()).unwrap_or_default();
        Ok(card)
    }

    async fn request(
        &self,
        id: &str,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> AppResult<Value> {
        let inst = self.instance(id).await.ok_or_else(|| not_running(id))?;
        let proc = inst.proc.as_ref().ok_or_else(|| not_running(id))?;
        proc.request(method, params, timeout).await
    }
}

async fn run(
    me: Weak<PluginService>,
    id: String,
    tool: String,
    args: Value,
    ctx: ToolCtx,
) -> AppResult<ToolOutput> {
    let svc = me.upgrade().ok_or_else(|| not_running(&id))?;
    let session = ctx.session_id.unwrap_or_default();
    svc.run_tool(&id, &tool, args, &session).await
}

impl PluginTools for PluginService {
    fn servers(&self) -> Vec<PluginServer> {
        let all = self.tools.servers.read().expect("plugin tools");
        all.values().map(|(s, _)| s.clone()).collect()
    }

    fn card(&self, plugin: &str, tool: &str, args: &Value) -> CardFuture {
        let (me, id, tool, args) = (
            self.me.clone(),
            plugin.to_string(),
            tool.to_string(),
            args.clone(),
        );
        Box::pin(async move {
            let svc = me.upgrade().ok_or_else(|| not_running(&id))?;
            svc.card_of(&id, &tool, &args).await
        })
    }

    fn approve(&self, call: Approved) {
        let mut all = self.tools.approved.lock().expect("approved calls");
        all.push((Instant::now(), call));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_declaration_is_left_out() {
        let tool = |over: Value| {
            let mut v = json!({"name": "shop_orders", "description": "x", "inputSchema": {"type": "object"}});
            for (k, x) in over.as_object().unwrap() {
                v[k] = x.clone();
            }
            declared(&v).map(|(t, ..)| t.ask)
        };
        assert_eq!(tool(json!({})), Some(Ask::Never));
        assert_eq!(tool(json!({"ask": true})), Some(Ask::Always));
        assert_eq!(
            tool(json!({"ask": ["send"]})),
            Some(Ask::On(vec!["send".into()]))
        );
        for bad in [
            json!({"name": "Shop"}),
            json!({"name": "a__b"}),
            json!({"name": ""}),
            json!({"name": "a".repeat(65)}),
            json!({"description": " "}),
            json!({"inputSchema": null}),
            json!({"ask": "send"}),
        ] {
            assert_eq!(tool(bad.clone()), None, "{bad}");
        }
    }

    #[test]
    fn an_approval_passes_the_same_call_once() {
        let t = ToolTable::default();
        let call = Approved {
            session: "S1".into(),
            plugin: "shop".into(),
            tool: "edit_shop_order".into(),
            args: json!({"action": "send_track", "lines": ["a"]}),
            stamp: json!("7"),
        };
        t.approved
            .lock()
            .unwrap()
            .push((Instant::now(), call.clone()));
        let other = json!({"action": "send_track", "lines": ["b"]});
        assert_eq!(t.take("S1", "shop", "edit_shop_order", &other), None);
        assert_eq!(t.take("S2", "shop", "edit_shop_order", &call.args), None);
        let same = json!({"lines": ["a"], "action": "send_track"});
        assert_eq!(
            t.take("S1", "shop", "edit_shop_order", &same),
            Some(json!("7"))
        );
        assert_eq!(t.take("S1", "shop", "edit_shop_order", &same), None);
    }
}
