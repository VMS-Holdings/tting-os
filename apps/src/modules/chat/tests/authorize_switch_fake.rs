//! 가짜 `claude` 로 엔진 배관 시험: authorize → 턴 끝 재기동(새 --mcp-config + --resume + 이어 가기),
//! 계정 전환 → 응답 중 세션 hold → 새 계정으로 --resume.
//! 키체인은 가짜 Runner, 홈은 임시 폴더다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::sync::broadcast::Receiver;
use tting_task_manager_base::AppResult;
use tting_task_manager_chat::{Accounts, Home, Out, Runner};
use tting_task_manager_chat::{AuthOutcome, Authorizer, engine_with, store};
use tting_task_manager_config::Config;
use tting_task_manager_mcp::{ToolCtx, ToolRegistry};
use tting_task_manager_secrets::{MemoryStore, SecretKey, SecretStore, SecretString};
use tting_task_manager_server_kit::ServerEvent;
use tting_task_manager_testkit::{TestCtx, repo_root};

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

fn args_lines(p: &Path) -> Vec<Vec<String>> {
    std::fs::read_to_string(p)
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn flag(args: &[String], f: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == f).map(|w| w[1].clone())
}

struct FakeAuth {
    calls: Mutex<Vec<String>>,
}

#[async_trait]
impl Authorizer for FakeAuth {
    async fn authorize(
        &self,
        _cfg: &Config,
        source: &str,
        account: Option<&str>,
    ) -> AppResult<AuthOutcome> {
        self.calls.lock().unwrap().push(source.into());
        Ok(AuthOutcome {
            status: "authorized".into(),
            url: None,
            account: account.map(String::from),
            note: None,
        })
    }
}

/// 메모리 키체인. 값은 `security -i` 의 표준 입력(16진수)으로 온다.
#[derive(Default)]
struct Kc(Mutex<BTreeMap<String, String>>);

#[async_trait]
impl Runner for Kc {
    async fn run(
        &self,
        bin: &str,
        args: &[String],
        stdin: Option<&str>,
        _t: Duration,
    ) -> AppResult<Out> {
        let mut m = self.0.lock().unwrap();
        let ok = |s: String| Out {
            ok: true,
            stdout: s,
            stderr: String::new(),
        };
        Ok(match (bin, args[0].as_str()) {
            ("security", "find-generic-password") => match m.get(&flag(args, "-s").unwrap()) {
                Some(v) if args.iter().any(|a| a == "-w") => ok(format!("{v}\n")),
                Some(_) => ok("\"acct\"<blob>=\"t\"".into()),
                None => Out::default(),
            },
            ("security", "-i") => {
                let parts: Vec<&str> = stdin.unwrap().split('"').collect();
                let hex = parts[5].as_bytes().chunks(2);
                let bytes = hex.map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16));
                let text = String::from_utf8(bytes.map(Result::unwrap).collect()).unwrap();
                m.insert(parts[3].into(), text);
                ok(String::new())
            }
            _ => ok(String::new()),
        })
    }
    fn has(&self, _bin: &str) -> bool {
        false
    }
}

fn fake_auth() -> Arc<FakeAuth> {
    Arc::new(FakeAuth {
        calls: Mutex::new(vec![]),
    })
}

// 가짜 claude 가 읽는 환경 변수를 바꾸므로 순서대로 돈다.
#[tokio::test(flavor = "multi_thread")]
async fn authorize_reconnect_and_account_switch() {
    if !tting_task_manager_platform::runs_shebang_scripts() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    authorize_reconnects(tmp.path()).await;
    account_switch_resumes(tmp.path()).await;
}

/// 실행 중이 아니면 인가만, 응답 중이면 턴 끝에 새 --mcp-config 로 다시 띄워 이어 간다.
async fn authorize_reconnects(tmp: &Path) {
    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let pool = ctx.app_sqlite().unwrap();
    let auth = fake_auth();
    let eng = engine_with(
        &ctx,
        Accounts::live_in(tmp, ctx.secrets.clone()),
        auth.clone(),
    );
    set_env(
        "TTING_TASK_MANAGER_CLAUDE_BIN",
        repo_root()
            .join("src/modules/chat/tests/fixtures/fake_claude.py")
            .to_str()
            .unwrap(),
    );
    let args_log = tmp.join("args.log");
    set_env("FAKE_ARGS_LOG", args_log.to_str().unwrap());
    let fx = tmp.join("turn.jsonl");
    std::fs::write(
        &fx,
        [
            json!({"type":"system","subtype":"init","session_id":"x"}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"찾는 중"}},"parent_tool_use_id":null}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"됐어요"}]},"parent_tool_use_id":null}),
            json!({"type":"result","subtype":"success","is_error":false,"result":"됐어요","total_cost_usd":0.0}),
        ]
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n"),
    )
    .unwrap();
    set_env("FAKE_FIXTURE", fx.to_str().unwrap());
    set_env("FAKE_HANG", "0");
    let go = tmp.join("go");
    set_env("FAKE_WAIT_FILE", go.to_str().unwrap());

    let mut reg = ToolRegistry::new("tting-task-manager", &["app-sessions/app-mcp-tools-chat"]);
    tting_task_manager_chat::tools(ctx.clone(), &mut reg).unwrap();
    assert!(reg.find("authorize").is_some());

    // 실행 중이 아닌 세션: 인가만, 재기동 없음 · 모르는 원본은 거절
    let s = tting_task_manager_chat::create_room(&ctx, None, Some("claude-haiku-5-5"), None, None)
        .await
        .unwrap();
    let tc = ToolCtx {
        session_id: Some(s.id.clone()),
        ..Default::default()
    };
    let out = reg
        .call("authorize", json!({"source": "linear"}), tc.clone())
        .await
        .unwrap();
    assert_eq!(out.result["reconnect"], false);
    assert!(
        reg.call("authorize", json!({"source": "dropbox"}), tc.clone())
            .await
            .is_err()
    );

    // 응답 중 authorize
    let mut rx = ctx.events.subscribe();
    eng.send(&s.id, "이슈 찾아줘", json!({})).await.unwrap();
    next_chat(&mut rx, &s.id, "text", 15).await.expect("text");
    assert!(eng.is_busy(&s.id));
    let out = reg
        .call("authorize", json!({"source": "notion"}), tc.clone())
        .await
        .unwrap();
    assert_eq!(out.result["reconnect"], true);
    assert_eq!(out.result["status"], "authorized");
    std::fs::write(&go, "").unwrap();
    let d1 = next_chat(&mut rx, &s.id, "done", 15).await.expect("done 1");
    assert_eq!(d1["continues"], true, "재기동이 이어지니 nudge 하지 않는다");
    next_chat(&mut rx, &s.id, "closed", 15)
        .await
        .expect("closed");
    let d2 = next_chat(&mut rx, &s.id, "done", 15).await.expect("done 2");
    assert_eq!(d2["continues"], false);
    let spawns = args_lines(&args_log);
    assert_eq!(spawns.len(), 2, "{spawns:?}");
    assert!(flag(&spawns[0], "--session-id").is_some());
    assert!(flag(&spawns[1], "--resume").is_some());
    assert_ne!(
        flag(&spawns[0], "--mcp-config"),
        flag(&spawns[1], "--mcp-config"),
        "새 --mcp-config"
    );
    let msgs = store::messages(pool, &s.id, None, 50).await.unwrap();
    let resumed = msgs
        .iter()
        .find(|m| m.meta["auto"] == "authorize")
        .expect("이어 가기 메시지");
    assert!(
        resumed
            .text
            .as_deref()
            .unwrap()
            .contains("Permissions renewed")
    );
    assert_eq!(*auth.calls.lock().unwrap(), vec!["linear", "notion"]);
    eng.stop(&s.id);
}

/// 계정 전환: 응답 중 Claude 세션을 hold → 키체인 교체 → --resume + 이어 가기.
async fn account_switch_resumes(tmp: &Path) {
    let args_log = tmp.join("args.log");
    let go = tmp.join("go");
    let home = Home::new(tmp.join("userhome"));
    let w = |p: PathBuf, v: Value| {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, v.to_string()).unwrap();
    };
    let login = |token: &str| json!({"claudeAiOauth": {"accessToken": token}}).to_string();
    w(
        home.claude_json(),
        json!({"oauthAccount": {"accountUuid": "ua", "emailAddress": "a@x.com"}}),
    );
    let kc = Arc::new(Kc::default());
    kc.0.lock()
        .unwrap()
        .insert("Claude Code-credentials".into(), login("ta"));
    let secrets = Arc::new(MemoryStore::default());
    let kept = json!({
        "who": {"id": "b", "email": "b@x.com", "org": null}, "login": login("tb"),
        "profile": {"accountUuid": "ub", "emailAddress": "b@x.com"},
    });
    secrets
        .set(
            &SecretKey::parse("agents/claude/b").unwrap(),
            SecretString::new(kept.to_string()),
        )
        .await
        .unwrap();
    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let pool = ctx.app_sqlite().unwrap();
    let eng = engine_with(
        &ctx,
        Accounts::new(home.clone(), kc.clone(), secrets),
        fake_auth(),
    );
    let _ = std::fs::remove_file(&go); // 첫 프로세스는 result 앞에서 멈춘다
    let s2 = tting_task_manager_chat::create_room(&ctx, None, Some("claude-haiku-5-5"), None, None)
        .await
        .unwrap();
    let mut rx = ctx.events.subscribe();
    eng.send(&s2.id, "길게 일해", json!({})).await.unwrap();
    next_chat(&mut rx, &s2.id, "text", 15).await.expect("text");
    // 첫 턴은 끝나지 않았지만 엔진에는 세션이 열린 상태 → 다음 프로세스는 --resume 이 되도록
    store::finish_turn(pool, &s2.id, 0.0, false).await.unwrap();
    // 재기동한 프로세스는 바로 끝내게 (첫 프로세스는 여전히 go 를 기다린다)
    let go2 = tmp.join("go2");
    std::fs::write(&go2, "").unwrap();
    set_env("FAKE_WAIT_FILE", go2.to_str().unwrap());
    let out = tting_task_manager_chat::rpc(ctx.clone())
        .call(
            "agents.switch",
            json!({"provider": "claude", "account": "b"}),
        )
        .await
        .unwrap();
    assert_eq!(out["held"], json!([s2.id.clone()]));
    assert_eq!(out["resumed"], json!([s2.id.clone()]));
    assert_eq!(kc.0.lock().unwrap()["Claude Code-credentials"], login("tb"));
    next_chat(&mut rx, &s2.id, "done", 15)
        .await
        .expect("이어 간 턴");
    let last = args_lines(&args_log).pop().unwrap();
    assert!(flag(&last, "--resume").is_some());
    let msgs = store::messages(pool, &s2.id, None, 50).await.unwrap();
    assert!(msgs.iter().any(|m| m.meta["auto"] == "account_switch"
        && m.text.as_deref().unwrap_or("").contains("Account switch")));
    eng.stop(&s2.id);
}
