//! 세션의 토큰과 문맥을 가짜 `claude` 로 확인한다: 턴마다 더하기 · 문맥 묻기 · 끊긴 턴과 앱이 세지 않은 세션을 기록 파일에 쌓인 것으로 맞추기.
//! 환경 변수를 바꾸므로 한 함수에서 차례로 돈다.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::broadcast::Receiver;
use tting_task_manager_chat::store::{self, NewSession, Session};
use tting_task_manager_chat::{engine, rpc};
use tting_task_manager_db::Store;
use tting_task_manager_server_kit::ServerEvent;
use tting_task_manager_testkit::{TestCtx, repo_root};

const MODEL: &str = "claude-haiku-5-5";

fn set_env(k: &str, v: &str) {
    // SAFETY: 이 파일의 시험은 하나라 다른 스레드가 같이 읽지 않는다
    unsafe { std::env::set_var(k, v) };
}

fn write_lines(path: &Path, lines: &[Value]) {
    let text: Vec<String> = lines.iter().map(Value::to_string).collect();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text.join("\n")).unwrap();
}

fn usage(input: i64, output: i64, cache_write: i64, cache_read: i64) -> Value {
    json!({"claude-haiku-5-5": {"inputTokens": input, "outputTokens": output, "cacheCreationInputTokens": cache_write, "cacheReadInputTokens": cache_read}})
}

fn answer(id: &str, input: i64, output: i64, cache_write: i64, cache_read: i64) -> Value {
    json!({"type": "assistant", "message": {"id": id, "usage": {
        "input_tokens": input, "output_tokens": output, "cache_creation_input_tokens": cache_write, "cache_read_input_tokens": cache_read,
    }}})
}

async fn until(db: &Store, id: &str, what: &str, check: impl Fn(&Session) -> bool) -> Session {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let s = store::get(db, id).await.unwrap();
        if check(&s) {
            return s;
        }
        assert!(tokio::time::Instant::now() < deadline, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn closed(events: &mut Receiver<ServerEvent>, id: &str) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let ev = tokio::time::timeout_at(deadline, events.recv()).await;
        let ev = ev.expect("closed").unwrap();
        if ev.kind == "chat" && ev.data["type"] == "closed" && ev.data["sessionId"] == id {
            return;
        }
    }
}

fn spent(s: &Session) -> [i64; 4] {
    let t = s.tokens;
    [t.input, t.output, t.cache_write, t.cache_read]
}

#[tokio::test(flavor = "multi_thread")]
async fn tokens_with_fake_claude() {
    if !tting_task_manager_platform::runs_shebang_scripts() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let transcripts = home.join(".claude/projects/-w-p");
    set_env(
        tting_task_manager_platform::AGENT_HOME_ENV,
        home.to_str().unwrap(),
    );
    let fixtures = repo_root().join("src/modules/chat/tests/fixtures");
    set_env(
        "TTING_TASK_MANAGER_CLAUDE_BIN",
        fixtures.join("fake_claude.py").to_str().unwrap(),
    );
    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let db = ctx.app_sqlite().unwrap().clone();
    let eng = engine(&ctx);

    // 1. 턴이 끝나면 그 턴의 몫(`model_usage_since_last_result`)을 더하고, 문맥을 물어 받은 답을 적는다
    let real: Vec<Value> = std::fs::read_to_string(fixtures.join("claude_usage.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let measured = real
        .iter()
        .find(|v| v["type"] == "control_response")
        .unwrap()["response"]["response"]
        .clone();
    let context_file = tmp.path().join("context.json");
    std::fs::write(&context_file, measured.to_string()).unwrap();
    set_env("FAKE_CONTEXT", context_file.to_str().unwrap());
    let turn = tmp.path().join("turn.jsonl");
    write_lines(
        &turn,
        &[
            json!({"type": "system", "subtype": "init", "session_id": "x"}),
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "done"}]}, "parent_tool_use_id": null}),
            // 누적(`modelUsage`)은 앞 프로세스의 것까지 들어 있어 더하지 않는다
            json!({"type": "result", "subtype": "success", "is_error": false, "result": "done", "total_cost_usd": 0.01,
                   "modelUsage": usage(900, 900, 900, 900), "model_usage_since_last_result": usage(4, 174, 19321, 43165)}),
        ],
    );
    set_env("FAKE_FIXTURE", turn.to_str().unwrap());
    set_env("FAKE_HANG", "0");
    let s = tting_task_manager_chat::create_room(&ctx, None, Some(MODEL), None, None)
        .await
        .unwrap();
    let mut events = ctx.events.subscribe();
    eng.send(&s.id, "첫 말", json!({})).await.unwrap();
    let after = until(&db, &s.id, "context saved", |s| s.context.is_some()).await;
    assert_eq!(spent(&after), [4, 174, 19321, 43165]);
    let context = after.context.unwrap();
    assert_eq!((context.tokens, context.max), (31_348, Some(1_000_000)));
    let parts = context.parts.unwrap();
    assert_eq!(parts.used.iter().map(|p| p.tokens).sum::<i64>(), 31_348);
    assert_eq!(parts.tools[0].name, "Bash");
    // 문맥은 `done` 뒤에 온다: 화면이 다시 읽게 알린다
    let mut told = false;
    while let Ok(ev) = events.try_recv() {
        told |= ev.kind == "changed" && ev.data["scope"] == "chat";
    }
    assert!(told);

    eng.send(&s.id, "한 번 더", json!({})).await.unwrap();
    let after = until(&db, &s.id, "second turn", |s| s.turns == 2).await;
    assert_eq!(spent(&after), [8, 348, 38642, 86330]);

    // 2. 답을 받다 멈춘 턴은 쓴 양을 알려 주지 않는다: 그 세션의 기록 파일에 쌓인 것에서 아직 더하지 않은 만큼 더한다
    let mut events = ctx.events.subscribe();
    eng.stop(&s.id);
    closed(&mut events, &s.id).await;
    set_env("FAKE_HANG", "1");
    eng.send(&s.id, "오래 걸리는 일", json!({})).await.unwrap();
    until(&db, &s.id, "third turn started", |_| eng.is_busy(&s.id)).await;
    write_lines(
        &transcripts.join(format!("{}.jsonl", s.claude_session_id)),
        &[
            answer("m1", 4, 174, 19321, 43165),
            answer("m2", 4, 174, 19321, 43165),
            answer("m3", 2, 60, 500, 50_000),
            answer("m3", 2, 60, 500, 50_000),
            // 멈출 때 CLI 가 남기는 누적. 쓰다 만 답의 출력은 여기에만 있다
            json!({"type": "cost-state", "totalCostUSD": 0.02, "modelUsage": usage(10, 420, 39142, 136_330)}),
        ],
    );
    eng.stop(&s.id);
    closed(&mut events, &s.id).await;
    let after = store::get(&db, &s.id).await.unwrap();
    assert_eq!(spent(&after), [10, 420, 39142, 136_330]);
    assert_eq!(after.turns, 2);
    assert_eq!(
        after.context.unwrap().tokens,
        31_348,
        "엔진이 잰 문맥은 그대로 둔다"
    );
    set_env("FAKE_HANG", "0");

    // 3. 앱이 세지 않은 세션(터미널에서 돈 것 · 이 값이 생기기 전의 것)은 처음 열 때 한 번 센다
    let old = store::create(
        &db,
        NewSession {
            kind: "terminal".into(),
            model: Some("claude-opus-5-5".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let file = transcripts.join(format!("{}.jsonl", old.claude_session_id));
    write_lines(
        &file,
        &[
            answer("a1", 2, 171, 19115, 12025),
            answer("a2", 2, 3, 206, 31140),
        ],
    );
    write_lines(
        &file.with_extension("").join("subagents/agent-1.jsonl"),
        &[answer("b1", 10, 20, 30, 40)],
    );
    let api = rpc(ctx.clone());
    let room = api
        .call("chat.room", json!({"session": old.id}))
        .await
        .unwrap();
    assert_eq!(
        room["tokens"],
        json!({"input": 14, "output": 194, "cache_write": 19351, "cache_read": 43205})
    );
    assert_eq!(
        room["context"],
        json!({"tokens": 31_348, "max": null, "parts": null})
    );
    std::fs::remove_file(&file).unwrap();
    let again = api
        .call("chat.room", json!({"session": old.id}))
        .await
        .unwrap();
    assert_eq!(again["tokens"], room["tokens"], "한 번만 센다");

    // Antigravity 대화는 기록 파일이 없다
    let agy = tting_task_manager_chat::create_room(
        &ctx,
        None,
        Some("agy:gemini-4-neon-high"),
        None,
        None,
    )
    .await
    .unwrap();
    let room = api
        .call("chat.room", json!({"session": agy.id}))
        .await
        .unwrap();
    assert_eq!(room["context"], Value::Null);
    assert_eq!(room["tokens"]["output"], 0);
}
