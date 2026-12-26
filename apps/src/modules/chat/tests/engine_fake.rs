//! ChatEngine 배관 시험: 가짜 `claude`(fixtures/fake_claude.py)로 권한 카드 · DB 기록 · cut · LoopGuard 를 확인한다.
//! 환경 변수를 바꾸므로 한 함수에서 차례로 돈다.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::broadcast::Receiver;
use tting_task_manager_base::AppError;
use tting_task_manager_chat::{ChatEngine, engine, store};
use tting_task_manager_runtime::{
    Approved, Ask, Card, CardFuture, CardRow, PluginServer, PluginTool, PluginTools,
};
use tting_task_manager_server_kit::ServerEvent;
use tting_task_manager_testkit::{TestCtx, repo_root};

fn write_fixture(dir: &Path, name: &str, lines: &[Value]) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(
        &p,
        lines
            .iter()
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    p
}

fn set_env(k: &str, v: &str) {
    // SAFETY: 이 파일의 시험은 하나라 다른 스레드가 같이 읽지 않는다
    unsafe { std::env::set_var(k, v) };
}

async fn next_chat(
    rx: &mut Receiver<ServerEvent>,
    session: &str,
    ty: &str,
    secs: u64,
) -> Option<Value> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    loop {
        let ev = tokio::time::timeout_at(deadline, rx.recv())
            .await
            .ok()?
            .ok()?;
        if ev.kind == "chat" && ev.data["sessionId"] == session && ev.data["type"] == ty {
            return Some(ev.data);
        }
    }
}

/// 다음 `ty` 이벤트 전까지 받은 chat 이벤트 종류들.
async fn collect_until(
    rx: &mut Receiver<ServerEvent>,
    session: &str,
    ty: &str,
    secs: u64,
) -> Vec<String> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    let mut seen = Vec::new();
    while let Ok(Ok(ev)) = tokio::time::timeout_at(deadline, rx.recv()).await {
        if ev.kind == "chat" && ev.data["sessionId"] == session {
            let t = ev.data["type"].as_str().unwrap_or("").to_string();
            seen.push(t.clone());
            if t == ty {
                break;
            }
        }
    }
    seen
}

/// `send` 만 승인을 받는 도구 하나. 주문 `gone` 은 카드를 만들지 못한다.
#[derive(Default)]
struct FakePlugin {
    approved: std::sync::Mutex<Vec<Approved>>,
}

impl PluginTools for FakePlugin {
    fn servers(&self) -> Vec<PluginServer> {
        let tool = PluginTool {
            name: "edit_shop_order".into(),
            read_only: false,
            ask: Ask::On(vec!["send".into()]),
        };
        vec![PluginServer {
            id: "shop".into(),
            version: "0.2.0".into(),
            name: "쇼핑몰".into(),
            about: "주문과 상품".into(),
            tools: vec![tool],
        }]
    }

    fn card(&self, _plugin: &str, _tool: &str, args: &Value) -> CardFuture {
        let id = args["id"].as_str().unwrap_or_default().to_string();
        Box::pin(async move {
            if id == "gone" {
                return Err(AppError::not_found("no such order"));
            }
            Ok(Card {
                from: "쇼핑몰".into(),
                title: "송장을 보낼까요?".into(),
                rows: vec![CardRow {
                    label: "주문".into(),
                    value: id,
                }],
                stamp: json!("v7"),
            })
        })
    }

    fn approve(&self, call: Approved) {
        self.approved.lock().unwrap().push(call);
    }
}

async fn plugin_card(t: &TestCtx, eng: &Arc<ChatEngine>, tmp: &Path, args_log: &Path) {
    let ctx = &t.ctx;
    let plugin = Arc::new(FakePlugin::default());
    let as_tools: Arc<dyn PluginTools> = plugin.clone();
    ctx.set_plugin_tools(&as_tools);
    let tool = "mcp__plugin-shop__edit_shop_order";
    let mut lines = vec![json!({"type":"system","subtype":"init","session_id":"x"})];
    let calls = [("note", "7"), ("send", "gone"), ("send", "7")];
    for (i, (action, id)) in calls.iter().enumerate() {
        let input = json!({"action": action, "id": id});
        let tu = format!("tu{i}");
        lines.push(json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":tu,"name":tool,"input":input}]},"parent_tool_use_id":null}));
        lines.push(json!({"type":"control_request","request_id":format!("req-{i}"),"request":{"subtype":"can_use_tool","tool_name":tool,"input":input,"tool_use_id":tu}}));
    }
    lines.push(json!({"type":"result","subtype":"success","is_error":false,"result":"보냈습니다"}));
    let file = write_fixture(tmp, "plugin.jsonl", &lines);
    set_env("FAKE_FIXTURE", file.to_str().unwrap());
    let s = tting_task_manager_chat::create_room(ctx, None, Some("claude-haiku-5-5"), None, None)
        .await
        .unwrap();
    let mut rx = ctx.events.subscribe();
    eng.send(&s.id, "7번 송장 보내줘", json!({})).await.unwrap();
    // 앞의 둘(카드가 필요 없는 일 · 할 수 없는 일)은 묻지 않고 지나간다
    let ap = next_chat(&mut rx, &s.id, "approval", 15)
        .await
        .expect("plugin approval");
    assert_eq!(ap["input"], json!({"action": "send", "id": "7"}));
    assert_eq!(ap["description"], "송장을 보낼까요?");
    let waiting = eng.approvals(&s.id);
    let card = waiting[0].card.as_ref().expect("card");
    assert_eq!(
        (card.from.as_str(), card.rows[0].value.as_str()),
        ("쇼핑몰", "7")
    );
    assert!(plugin.approved.lock().unwrap().is_empty());
    eng.approve(&s.id, ap["requestId"].as_str().unwrap(), true)
        .unwrap();
    let let_through = plugin.approved.lock().unwrap().clone();
    assert_eq!(let_through.len(), 1);
    assert_eq!(let_through[0].session, s.id);
    assert_eq!(let_through[0].tool, "edit_shop_order");
    assert_eq!(let_through[0].stamp, "v7");
    next_chat(&mut rx, &s.id, "done", 15).await.expect("done");
    let log = std::fs::read_to_string(args_log).unwrap();
    let last: Vec<String> = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    let has = |what: &str| last.iter().any(|a| a.contains(what));
    assert!(has("`plugin-shop` — 쇼핑몰: 주문과 상품"), "{last:?}");
    assert!(has(&format!("\"{tool}\"")), "{last:?}");
    eng.stop(&s.id);
    let _ = next_chat(&mut rx, &s.id, "closed", 5).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn engine_with_fake_claude() {
    if !tting_task_manager_platform::runs_shebang_scripts() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let pool = ctx.app_sqlite().unwrap().clone();
    let eng = engine(&ctx);
    set_env(
        "TTING_TASK_MANAGER_CLAUDE_BIN",
        repo_root()
            .join("src/modules/chat/tests/fixtures/fake_claude.py")
            .to_str()
            .unwrap(),
    );
    let args_log = tmp.path().join("args.log");
    set_env("FAKE_ARGS_LOG", args_log.to_str().unwrap());

    // 1. 권한 카드 (app 대화의 queue_output) → 허락 → 결과 · 완료 · DB
    let ask = write_fixture(
        tmp.path(),
        "ask.jsonl",
        &[
            json!({"type":"system","subtype":"init","session_id":"x"}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"보낼게요"}},"parent_tool_use_id":null}),
            json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"tu1","name":"mcp__tting-task-manager__queue_output","input":{"kind":"slack_dm","payload":{"text":"hi"}}}]},"parent_tool_use_id":null}),
            json!({"type":"control_request","request_id":"req-1","request":{"subtype":"can_use_tool","tool_name":"mcp__tting-task-manager__queue_output","input":{"kind":"slack_dm","payload":{"text":"hi"}},"tool_use_id":"tu1"}}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"보냈습니다"}]},"parent_tool_use_id":null}),
            json!({"type":"result","subtype":"success","is_error":false,"result":"보냈습니다","total_cost_usd":0.01}),
        ],
    );
    set_env("FAKE_FIXTURE", ask.to_str().unwrap());
    set_env("FAKE_HANG", "0");
    let s = tting_task_manager_chat::create_room(&ctx, None, Some("claude-haiku-5-5"), None, None)
        .await
        .unwrap();
    let mut rx = ctx.events.subscribe();
    let mut began = ctx.events.subscribe();
    eng.send(&s.id, "DM 보내줘", json!({})).await.unwrap();
    // `turn` 뒤, 프로세스가 일을 받은 다음에 대화가 바뀌었다고 한 번 더 알린다: 그때 읽어야 「작업 중」이 보인다 (#363)
    let mut order = Vec::new();
    while let Ok(ev) = began.try_recv() {
        if ev.kind == "chat" && ev.data["type"] == "turn" {
            order.push("turn");
        } else if ev.kind == "changed" && ev.data["scope"] == "chat" {
            order.push("changed");
        }
    }
    let turn = order.iter().position(|k| *k == "turn").expect("turn");
    assert!(order[turn..].contains(&"changed"), "{order:?}");
    assert!(eng.processes().iter().any(|p| p.session == s.id && p.busy));
    let ap = next_chat(&mut rx, &s.id, "approval", 15)
        .await
        .expect("approval");
    assert_eq!(ap["tool"], "mcp__tting-task-manager__queue_output");
    assert_eq!(eng.approvals(&s.id).len(), 1);
    eng.approve(&s.id, ap["requestId"].as_str().unwrap(), true)
        .unwrap();
    let seen = collect_until(&mut rx, &s.id, "done", 15).await;
    assert!(seen.contains(&"approval_answered".to_string()), "{seen:?}");
    assert!(seen.contains(&"tool_result".to_string()), "{seen:?}");
    assert_eq!(seen.last().map(String::as_str), Some("done"));
    let after = store::get(&pool, &s.id).await.unwrap();
    assert_eq!(after.turns, 1);
    assert!(after.engine_started);
    assert!((after.cost_usd - 0.01).abs() < 1e-6);
    let msgs = store::messages(&pool, &s.id, None, 50).await.unwrap();
    let roles: Vec<&str> = msgs.iter().map(|m| m.role.as_str()).collect();
    assert_eq!(roles, ["user", "tool", "assistant"]);
    assert_eq!(msgs[1].meta["tool"]["isError"], false);
    assert!(
        msgs[1]
            .text
            .as_deref()
            .unwrap()
            .starts_with("mcp__tting-task-manager__queue_output")
    );
    let args: Vec<String> = serde_json::from_str(
        std::fs::read_to_string(&args_log)
            .unwrap()
            .lines()
            .next()
            .unwrap(),
    )
    .unwrap();
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--session-id" && w[1] == after.claude_session_id)
    );
    assert!(
        args.iter()
            .any(|a| a.contains("mcp__tting-task-manager__queue_output")),
        "ASK 규칙이 --settings 에"
    );
    eng.stop(&s.id);
    let _ = next_chat(&mut rx, &s.id, "closed", 5).await;

    // 2. 같은 방 다음 발화는 --resume, 바꾼 노력은 여기부터
    tting_task_manager_chat::set_model(&ctx, &s.id, "claude-haiku-5-5-low")
        .await
        .unwrap();
    eng.send(&s.id, "한 번 더", json!({})).await.unwrap();
    let ap = next_chat(&mut rx, &s.id, "approval", 15)
        .await
        .expect("approval 2");
    eng.approve(&s.id, ap["requestId"].as_str().unwrap(), false)
        .unwrap();
    next_chat(&mut rx, &s.id, "done", 15).await.expect("done 2");
    let last_args: Vec<String> = serde_json::from_str(
        std::fs::read_to_string(&args_log)
            .unwrap()
            .lines()
            .last()
            .unwrap(),
    )
    .unwrap();
    assert!(last_args.windows(2).any(|w| w[0] == "--resume"));
    for pair in [["--model", "claude-haiku-5-5"], ["--effort", "low"]] {
        assert!(last_args.windows(2).any(|w| w == pair), "{last_args:?}");
    }
    let msgs = store::messages(&pool, &s.id, None, 50).await.unwrap();
    assert_eq!(
        msgs.iter().rfind(|m| m.role == "tool").unwrap().meta["tool"]["isError"],
        true,
        "거절은 오류 결과"
    );

    // 쉬는 사이 앱 언어가 바뀌면 다음 말부터 새 언어의 규칙으로 잇는다. 그대로면 프로세스도 그대로다
    let runs = || -> Vec<Vec<String>> {
        let log = std::fs::read_to_string(&args_log).unwrap();
        log.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    };
    for (lang, name) in [("ja", "Japanese (`ja`)"), ("ko", "Korean (`ko`)")] {
        let before = runs().len();
        let file = ctx.paths.config_file();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, format!("language: {lang}\n")).unwrap();
        ctx.reload_config().unwrap();
        for text in ["이어서", "또 이어서"] {
            eng.send(&s.id, text, json!({})).await.unwrap();
            let ap = next_chat(&mut rx, &s.id, "approval", 15)
                .await
                .expect("approval after language change");
            eng.approve(&s.id, ap["requestId"].as_str().unwrap(), true)
                .unwrap();
            next_chat(&mut rx, &s.id, "done", 15)
                .await
                .expect("done after language change");
        }
        let all = runs();
        assert_eq!(all.len(), before + 1, "{lang}");
        let last = all.last().unwrap();
        assert!(last.iter().any(|a| a == "--resume"));
        assert!(last.iter().any(|a| a.contains(name)), "{last:?}");
    }
    eng.stop(&s.id);

    // 플러그인 도구: 카드는 플러그인이 쓴 글로, 허용은 앱 서버에 먼저 알린 뒤에 넘긴다
    plugin_card(&t, &eng, tmp.path(), &args_log).await;

    // 3. Run 세션은 카드 없이 자동 허락, cut 된 프로세스는 error/done 을 내지 않는다
    set_env("FAKE_HANG", "1");
    let r = store::create(
        &pool,
        store::NewSession {
            kind: "run".into(),
            model: Some("claude-haiku-5-5".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut rx = ctx.events.subscribe();
    eng.send(&r.id, "시작", json!({})).await.unwrap();
    next_chat(&mut rx, &r.id, "tool_result", 15)
        .await
        .expect("자동 허락된 결과");
    assert!(eng.is_busy(&r.id));
    assert!(eng.approvals(&r.id).is_empty());
    set_env("FAKE_HANG", "0");
    let was_busy = eng
        .restart(&r.id, Some("이어서"), json!({"auto": "restart_session"}))
        .await
        .unwrap();
    assert!(was_busy);
    let seen = collect_until(&mut rx, &r.id, "done", 15).await;
    assert!(
        !seen.contains(&"error".to_string()),
        "cut 은 오류가 아니다: {seen:?}"
    );
    assert_eq!(
        seen.iter().filter(|t| *t == "done").count(),
        1,
        "새 프로세스의 done 하나만: {seen:?}"
    );
    eng.stop(&r.id);

    // 4. LoopGuard: 같은 호출 10번 → error + loop_break
    let mut lines = vec![json!({"type":"system","subtype":"init","session_id":"y"})];
    for i in 0..10 {
        lines.push(json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":format!("b{i}"),"name":"Bash","input":{"command":"ls","description":"d"}}]},"parent_tool_use_id":null}));
        lines.push(json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":format!("b{i}"),"content":"x","is_error":false}]},"parent_tool_use_id":null}));
    }
    lines.push(json!({"type":"result","subtype":"success","is_error":false,"result":"","total_cost_usd":0.0}));
    let lp = write_fixture(tmp.path(), "loop.jsonl", &lines);
    set_env("FAKE_FIXTURE", lp.to_str().unwrap());
    let l = store::create(
        &pool,
        store::NewSession {
            kind: "run".into(),
            model: Some("claude-haiku-5-5".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut rx = ctx.events.subscribe();
    eng.send(&l.id, "돌아", json!({})).await.unwrap();
    let err = next_chat(&mut rx, &l.id, "error", 15)
        .await
        .expect("loop error");
    assert!(err["message"].as_str().unwrap().contains("10회"));
    let msgs = store::messages(&pool, &l.id, None, 100).await.unwrap();
    assert!(
        msgs.iter()
            .any(|m| m.meta["loop_break"] == true && m.meta["is_error"] == true)
    );
    assert_eq!(msgs.iter().filter(|m| m.role == "tool").count(), 10);

    // 5. 첫 턴이 끝나기 전에 끊겨도(앱 다시 켜기) 다음 발화는 그 세션을 --resume 으로 잇는다
    let first = write_fixture(
        tmp.path(),
        "first.jsonl",
        &[
            json!({"type":"system","subtype":"init","session_id":"from-cli"}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"하는 중"}]},"parent_tool_use_id":null}),
            json!({"type":"result","subtype":"success","is_error":false,"result":"끝","total_cost_usd":0.0}),
        ],
    );
    set_env("FAKE_FIXTURE", first.to_str().unwrap());
    set_env("FAKE_HANG", "1");
    let c = tting_task_manager_chat::create_room(&ctx, None, Some("claude-haiku-5-5"), None, None)
        .await
        .unwrap();
    eng.send(&c.id, "오래 걸리는 일", json!({})).await.unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !store::get(&pool, &c.id).await.unwrap().engine_started {
        assert!(
            tokio::time::Instant::now() < deadline,
            "init 뒤에는 세션이 있다"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(store::get(&pool, &c.id).await.unwrap().turns, 0);
    let mut rx = ctx.events.subscribe();
    eng.stop(&c.id);
    let _ = next_chat(&mut rx, &c.id, "closed", 5).await;
    set_env("FAKE_HANG", "0");
    eng.send(&c.id, "이어서", json!({})).await.unwrap();
    next_chat(&mut rx, &c.id, "done", 15)
        .await
        .expect("이어서 done");
    let last: Vec<String> = serde_json::from_str(
        std::fs::read_to_string(&args_log)
            .unwrap()
            .lines()
            .last()
            .unwrap(),
    )
    .unwrap();
    assert!(
        last.windows(2)
            .any(|w| w[0] == "--resume" && w[1] == c.claude_session_id),
        "{last:?}"
    );
    eng.stop(&c.id);

    // 6. 이미 그렇게 막힌 세션(「이미 쓰는 세션」 오류)은 다음 발화부터 잇는다
    set_env("FAKE_IN_USE", "1");
    let d = tting_task_manager_chat::create_room(&ctx, None, Some("claude-haiku-5-5"), None, None)
        .await
        .unwrap();
    let mut rx = ctx.events.subscribe();
    eng.send(&d.id, "다시", json!({})).await.unwrap();
    let err = next_chat(&mut rx, &d.id, "error", 15)
        .await
        .expect("막힌 세션");
    assert!(err["message"].as_str().unwrap().contains("already in use"));
    let _ = next_chat(&mut rx, &d.id, "closed", 5).await;
    assert!(store::get(&pool, &d.id).await.unwrap().engine_started);
    eng.send(&d.id, "한 번 더", json!({})).await.unwrap();
    next_chat(&mut rx, &d.id, "done", 15)
        .await
        .expect("이어서 done");
    let last: Vec<String> = serde_json::from_str(
        std::fs::read_to_string(&args_log)
            .unwrap()
            .lines()
            .last()
            .unwrap(),
    )
    .unwrap();
    assert!(
        last.windows(2)
            .any(|w| w[0] == "--resume" && w[1] == d.claude_session_id)
    );
    set_env("FAKE_IN_USE", "0");
    eng.stop(&d.id);

    // 7. 안 읽은 답: 멈춘 턴은 답이 아니고, 스스로 끝난 답은 `done` 을 받았을 때 이미 남아 있다. 방을 열면(`chat.seen`) 읽음
    let plain = write_fixture(
        tmp.path(),
        "plain.jsonl",
        &[
            json!({"type":"system","subtype":"init","session_id":"z"}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"답"}},"parent_tool_use_id":null}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"답입니다"}]},"parent_tool_use_id":null}),
            json!({"type":"result","subtype":"success","is_error":false,"result":"답입니다","total_cost_usd":0.0}),
        ],
    );
    set_env("FAKE_FIXTURE", plain.to_str().unwrap());
    pool.write(|tx| {
        tting_task_manager_db::exec(
            tx,
            "INSERT INTO items (id, kind, title, source, source_id) VALUES ('T1', 'task', 't', 'manual', 'T1')",
            [],
        )
    })
    .await
    .unwrap();
    let room = tting_task_manager_chat::create_room(
        &ctx,
        Some("#T1"),
        Some("claude-haiku-5-5"),
        None,
        None,
    )
    .await
    .unwrap();
    let unseen = || async {
        let rows = pool.read(store::unseen_answers).await.unwrap();
        rows.iter().any(|(id, _)| *id == room.id)
    };
    set_env("FAKE_HANG", "1");
    let mut rx = ctx.events.subscribe();
    eng.send(&room.id, "질문", json!({})).await.unwrap();
    next_chat(&mut rx, &room.id, "text", 15)
        .await
        .expect("답 글");
    eng.stop(&room.id);
    let _ = next_chat(&mut rx, &room.id, "closed", 5).await;
    assert!(!unseen().await, "멈춘 턴은 답이 아니다");
    set_env("FAKE_HANG", "0");
    eng.send(&room.id, "다시", json!({})).await.unwrap();
    next_chat(&mut rx, &room.id, "done", 15)
        .await
        .expect("done 7");
    assert!(unseen().await);
    let rpc = tting_task_manager_chat::rpc(ctx.clone());
    let seen = json!({"session": room.id});
    rpc.call("chat.seen", seen).await.unwrap();
    assert!(!unseen().await);
    eng.stop(&room.id);

    // 8. 앱 안의 결과 반영은 대화에서도 카드 없이 이어서 끝난다
    let app = |t: &str| format!("mcp__tting-task-manager__{t}");
    let calls = [
        (
            "review_knowledge",
            json!({"id": "k1", "verdict": "confirm"}),
        ),
        ("review_knowledge", json!({"id": "k2", "verdict": "reject"})),
        (
            "resolve_conflict",
            json!({"id": "c1", "resolution": "keep_a"}),
        ),
        (
            "report",
            json!({"ref": "#T1", "kind": "done", "text": "끝"}),
        ),
        ("decide", json!({"ref": "#T1", "action": "done"})),
    ];
    let mut lines = vec![json!({"type":"system","subtype":"init","session_id":"z"})];
    for (i, (tool, input)) in calls.iter().enumerate() {
        let id = format!("n{i}");
        lines.push(json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":id,"name":app(tool),"input":input}]},"parent_tool_use_id":null}));
        lines.push(json!({"type":"control_request","request_id":format!("req-{id}"),"request":{"subtype":"can_use_tool","tool_name":app(tool),"input":input,"tool_use_id":id}}));
    }
    lines.push(json!({"type":"result","subtype":"success","is_error":false,"result":"끝","total_cost_usd":0.0}));
    let apply = write_fixture(tmp.path(), "apply.jsonl", &lines);
    set_env("FAKE_FIXTURE", apply.to_str().unwrap());
    let new_room = |task: Option<&'static str>| {
        let ctx = ctx.clone();
        async move {
            tting_task_manager_chat::create_room(&ctx, task, Some("claude-haiku-5-5"), None, None)
                .await
                .unwrap()
                .id
        }
    };
    for task in [None, Some("#T1")] {
        let id = new_room(task).await;
        let mut rx = ctx.events.subscribe();
        eng.send(&id, "반영해줘", json!({})).await.unwrap();
        let seen = collect_until(&mut rx, &id, "done", 15).await;
        assert_eq!(seen.last().map(String::as_str), Some("done"), "{seen:?}");
        assert!(!seen.contains(&"approval".to_string()), "{seen:?}");
        let msgs = store::messages(&pool, &id, None, 50).await.unwrap();
        let ok = msgs.iter().filter(|m| m.meta["tool"]["isError"] == false);
        assert_eq!(ok.count(), calls.len());
        let args = runs().pop().unwrap();
        let at = args.iter().position(|a| a == "--settings").unwrap();
        for (tool, _) in &calls {
            assert!(!args[at + 1].contains(&app(tool)), "{tool}: {args:?}");
        }
        eng.stop(&id);
    }

    // 사용자가 설정에서 더한 승인 도구는 카드가 뜨고, 막은 도구는 카드 없이 거절된다
    for (rule, card) in [("ask", true), ("deny", false)] {
        let yml = format!(
            "work:\n  chat:\n    {rule}: [{}]\n",
            app("review_knowledge")
        );
        std::fs::write(ctx.paths.config_file(), yml).unwrap();
        ctx.reload_config().unwrap();
        let id = new_room(None).await;
        let mut rx = ctx.events.subscribe();
        eng.send(&id, "반영해줘", json!({})).await.unwrap();
        if card {
            for _ in 0..2 {
                let ap = next_chat(&mut rx, &id, "approval", 15).await.expect(rule);
                assert_eq!(ap["tool"], app("review_knowledge"));
                eng.approve(&id, ap["requestId"].as_str().unwrap(), true)
                    .unwrap();
            }
        }
        let seen = collect_until(&mut rx, &id, "done", 15).await;
        assert_eq!(seen.last().map(String::as_str), Some("done"), "{seen:?}");
        assert!(!seen.contains(&"approval".to_string()), "{seen:?}");
        let msgs = store::messages(&pool, &id, None, 50).await.unwrap();
        let denied = msgs.iter().filter(|m| m.meta["tool"]["isError"] == true);
        assert_eq!(denied.count(), if card { 0 } else { 2 }, "{rule}");
        eng.stop(&id);
    }
}
