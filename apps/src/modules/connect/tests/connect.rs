//! `/mcp/connect` 시험: 실제 `skills/` 로 도구 등록(DB 없이) + HTTP 로 띄운 라우터에 JSON-RPC 로
//! 할 일 · Run(가짜 엔진) · 대화(가짜 `claude`) 를 돌린다.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_config::{Config, Paths};
use tting_task_manager_mcp::{ToolRegistry, mcp_router};
use tting_task_manager_runs::fake::FakeDriver;
use tting_task_manager_runs::{TICKET_WAIT, service_with};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::repo_root;

const TOOLS: [&str; 26] = [
    "accept_run",
    "answer_approval",
    "create_chat",
    "create_task",
    "decide_task",
    "discard_run",
    "edit_chat",
    "get_chat",
    "get_run",
    "get_task",
    "get_today",
    "list_approvals",
    "list_chats",
    "list_models",
    "list_runs",
    "list_tasks",
    "move_task",
    "reply_run",
    "report_task",
    "restart_run",
    "search_all",
    "send_chat_message",
    "start_run",
    "stop_chat",
    "stop_run",
    "update_task",
];

fn registry(ctx: &Arc<Ctx>) -> ToolRegistry {
    let mut rpc = tting_task_manager_server_kit::Rpc::new();
    rpc.merge(tting_task_manager_app::rpc(ctx.clone()))
        .merge(tting_task_manager_chat::rpc(ctx.clone()))
        .merge(tting_task_manager_runs::rpc(ctx.clone()));
    let mut reg = ToolRegistry::new(
        "tting-task-manager-connect",
        &["app-sessions/connect-mcp-tools"],
    )
    .guide(tting_task_manager_connect::guide(ctx));
    tting_task_manager_connect::tools(ctx.clone(), Arc::new(rpc), &mut reg).unwrap();
    reg
}

#[test]
fn registers_connect_tools() {
    let home = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_test(
        Paths::at(home.path().to_path_buf(), repo_root()),
        Config::default(),
        Default::default(),
    );
    let reg = registry(&ctx);
    let mut names = reg.names();
    names.sort();
    assert_eq!(names, TOOLS);
    let t = reg.find("send_chat_message").unwrap();
    assert!(t.description.contains("waits until"));
    assert_eq!(t.input_schema["required"], json!(["session", "text"]));
}

struct Client {
    url: String,
    http: reqwest::Client,
}

impl Client {
    async fn rpc(&self, method: &str, params: Value) -> Value {
        self.http
            .post(&self.url)
            .json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    /// 도구를 부르고 둘째 블록(JSON)을 돌려준다. 거부되면 그 글로 실패한다.
    async fn tool(&self, name: &str, args: Value) -> Value {
        let r = self
            .rpc("tools/call", json!({"name": name, "arguments": args}))
            .await;
        let content = &r["result"]["content"];
        assert_ne!(r["result"]["isError"], true, "{name}: {content}");
        assert_eq!(content.as_array().unwrap().len(), 2, "{name}");
        serde_json::from_str(content[1]["text"].as_str().unwrap()).unwrap()
    }
}

async fn serve(reg: ToolRegistry) -> Client {
    let base = tting_task_manager_testkit::serve(
        axum::Router::new().nest("/mcp/connect", mcp_router(Arc::new(reg))),
    )
    .await;
    Client {
        url: format!("{base}/mcp/connect"),
        http: reqwest::Client::builder().no_proxy().build().unwrap(),
    }
}

fn set_env(k: &str, v: &str) {
    // 시험 한 함수에서만 쓴다
    unsafe { std::env::set_var(k, v) };
}

#[tokio::test(flavor = "multi_thread")]
async fn tasks_runs_chats_over_http() {
    if !tting_task_manager_platform::runs_shebang_scripts() {
        return;
    }
    let t = tting_task_manager_testkit::TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let tmp = tempfile::tempdir().unwrap();
    service_with(&ctx, Arc::new(FakeDriver::default()), TICKET_WAIT);
    let c = serve(registry(&ctx)).await;

    let init = c
        .rpc("initialize", json!({"protocolVersion": "2025-06-18"}))
        .await;
    assert_eq!(
        init["result"]["serverInfo"]["name"],
        "tting-task-manager-connect"
    );
    let guide = init["result"]["instructions"].as_str().unwrap();
    assert!(guide.contains(&ctx.lang_label()), "{guide}");
    let list = c.rpc("tools/list", json!({})).await;
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), TOOLS.len());
    let ro = |n: &str| {
        tools.iter().find(|t| t["name"] == n).unwrap()["annotations"]["readOnlyHint"] == true
    };
    assert!(ro("get_task") && ro("list_runs") && ro("search_all"));
    assert!(!ro("create_task") && !ro("send_chat_message"));

    // 할 일: 만들기 → 읽기 → 옮기기 → 보고 → 목록
    let t = c
        .tool(
            "create_task",
            json!({"title": "바깥에서 만든 일", "priority": "P1"}),
        )
        .await;
    let r = t["ref"].as_str().unwrap().to_string();
    assert_eq!(t["status"], "todo");
    let d = c.tool("get_task", json!({"ref": r})).await;
    assert_eq!(d["item"]["title"], "바깥에서 만든 일");
    let m = c
        .tool("move_task", json!({"ref": r, "status": "in_review"}))
        .await;
    assert_eq!(m["status"], "in_review");
    let rep = c
        .tool(
            "report_task",
            json!({"ref": r, "kind": "progress", "text": "반쯤 했다"}),
        )
        .await;
    assert_eq!(rep["item"]["ref"], r.as_str());
    let d = c.tool("get_task", json!({"ref": r})).await;
    assert_eq!(d["comments"].as_array().unwrap().len(), 1);
    let ls = c.tool("list_tasks", json!({"status": "open"})).await;
    assert!(
        ls["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["ref"] == r.as_str())
    );
    let dec = c
        .tool("decide_task", json!({"ref": r, "action": "tomorrow"}))
        .await;
    assert_eq!(dec["item"]["ref"], r.as_str());
    assert!(c.tool("get_today", json!({})).await["summary"].is_object());
    // 없는 인자 · 틀린 값은 도구 오류(isError)로 돌아온다
    let bad = c
        .rpc(
            "tools/call",
            json!({"name": "move_task", "arguments": {"ref": r, "status": "nope"}}),
        )
        .await;
    assert_eq!(bad["result"]["isError"], true);

    // Run: 시작 → 계획 단계로 들어감 → 읽기 → 멈춤
    let run = c
        .tool("start_run", json!({"task": r, "note": "README 를 고친다"}))
        .await;
    let id = run["id"].as_str().unwrap().to_string();
    let mut state = String::new();
    for _ in 0..50 {
        state = c.tool("get_run", json!({"run": id})).await["state"]
            .as_str()
            .unwrap()
            .to_string();
        if state != "queued" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(state, "planning");
    let runs = c
        .tool("list_runs", json!({"task": r, "state": "live"}))
        .await;
    assert_eq!(runs["items"].as_array().unwrap().len(), 1);
    let stopped = c.tool("stop_run", json!({"run": id})).await;
    assert_eq!(stopped["state"], "stopped");

    // 대화: 가짜 claude 로 만들기 → 보내고 답 기다리기 → 메시지 읽기
    let fixture = tmp.path().join("reply.jsonl");
    std::fs::write(
        &fixture,
        [
            json!({"type":"system","subtype":"init","session_id":"x"}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"안녕하세요, 바깥 손님"}]},"parent_tool_use_id":null}),
            json!({"type":"result","subtype":"success","is_error":false,"result":"안녕하세요, 바깥 손님","total_cost_usd":0.001}),
        ]
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n"),
    )
    .unwrap();
    set_env("TTING_TASK_MANAGER_NO_KEYCHAIN", "1");
    set_env(
        "TTING_TASK_MANAGER_CLAUDE_BIN",
        repo_root()
            .join("src/modules/chat/tests/fixtures/fake_claude.py")
            .to_str()
            .unwrap(),
    );
    set_env("FAKE_FIXTURE", fixture.to_str().unwrap());
    set_env("FAKE_HANG", "0");
    let models = c.tool("list_models", json!({})).await;
    let haiku = models["chat_models"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|m| m.contains("haiku"))
        .unwrap()
        .to_string();
    let room = c.tool("create_chat", json!({"model": haiku})).await;
    let session = room["id"].as_str().unwrap().to_string();
    let sent = c
        .tool(
            "send_chat_message",
            json!({"session": session, "text": "안녕?", "timeout_secs": 20}),
        )
        .await;
    assert_eq!(sent["state"], "done", "{sent}");
    assert!(sent["reply"].as_str().unwrap().contains("바깥 손님"));
    let got = c
        .tool("get_chat", json!({"session": session, "limit": 10}))
        .await;
    let roles: Vec<&str> = got["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["role"].as_str())
        .collect();
    assert_eq!(roles, ["user", "assistant"]);
    assert_eq!(got["session"]["model"], haiku.as_str());
    let rooms = c.tool("list_chats", json!({})).await;
    assert!(
        rooms["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == session.as_str())
    );
    assert!(c.tool("list_approvals", json!({})).await["items"].is_array());
    let quick = c
        .tool(
            "send_chat_message",
            json!({"session": session, "text": "또", "wait": false}),
        )
        .await;
    assert_eq!(quick["state"], "sent");
    c.tool("stop_chat", json!({"session": session})).await;

    let topic = c
        .tool(
            "edit_chat",
            json!({"action": "create_topic", "title": "행사"}),
        )
        .await["id"]
        .clone();
    let into = json!({"session": session, "action": "set_topic", "topic": topic});
    c.tool("edit_chat", into).await;
    let rename = json!({"action": "rename_topic", "topic": topic, "title": "가을 행사"});
    c.tool("edit_chat", rename).await;
    let rooms = c.tool("list_chats", json!({})).await;
    assert_eq!(rooms["topics"][0]["title"], "가을 행사");
    let got = c.tool("get_chat", json!({"session": session})).await;
    assert_eq!(got["session"]["topic_id"], topic);
    let gone = json!({"action": "delete_topic", "topic": topic});
    c.tool("edit_chat", gone).await;
    let got = c.tool("get_chat", json!({"session": session})).await;
    assert!(got["session"]["topic_id"].is_null());
}
