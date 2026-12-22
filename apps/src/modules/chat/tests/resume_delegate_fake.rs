//! 끊긴 답 이어 가기 · 맡긴 일 · 대화가 만든 파일을 가짜 `claude` 로 확인한다. 환경 변수를 바꾸므로 한 함수에서 차례로 돈다.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_chat::{engine, store};
use tting_task_manager_db::{Store, exec};
use tting_task_manager_mcp::{ToolCtx, ToolRegistry};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::{TestCtx, repo_root};

const MODEL: &str = "claude-haiku-5-5";

fn set_env(k: &str, v: &str) {
    // SAFETY: 이 파일의 시험은 하나라 다른 스레드가 같이 읽지 않는다
    unsafe { std::env::set_var(k, v) };
}

fn script(dir: &Path, name: &str, lines: &[Value]) -> PathBuf {
    let p = dir.join(name);
    let text: Vec<String> = lines.iter().map(Value::to_string).collect();
    std::fs::write(&p, text.join("\n")).unwrap();
    p
}

fn init() -> Value {
    json!({"type": "system", "subtype": "init", "session_id": "x"})
}

fn delta(text: &str) -> Value {
    json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": text}}, "parent_tool_use_id": null})
}

fn said(text: &str) -> Value {
    json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}, "parent_tool_use_id": null})
}

fn result(text: &str) -> Value {
    json!({"type": "result", "subtype": "success", "is_error": false, "result": text, "total_cost_usd": 0.0})
}

/// 이미 끝난 일이 저장될 때까지 기다린다.
async fn until<F, Fut>(what: &str, mut check: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while !check().await {
        assert!(tokio::time::Instant::now() < deadline, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn idle(ctx: &Arc<Ctx>, db: &Store, id: &str) {
    until("turn finished", || async {
        !engine(ctx).is_busy(id) && store::get(db, id).await.unwrap().turns > 0
    })
    .await;
}

/// `seq` 의 말에 답을 쓰다 앱이 꺼진 상태로 만든다.
async fn cut(db: &Store, id: &str, seq: i64, draft: &str, resumes: i64) {
    let (id, draft) = (id.to_owned(), draft.to_owned());
    db.write(move |tx| {
        exec(
            tx,
            "UPDATE chat_sessions SET turn_started_at = 1766300000000, draft = ?2, resumes = ?3, turn_seq = ?4 WHERE id = ?1",
            (&id, &draft, resumes, seq),
        )
    })
    .await
    .unwrap();
}

/// 앱을 다시 켰을 때 하는 일. 이어 간 대화의 수.
async fn restart(ctx: &Arc<Ctx>) -> usize {
    let eng = engine(ctx);
    let ids = eng.settle().await.unwrap();
    eng.recover(ids).await.unwrap()
}

async fn draft_of(db: &Store, id: &str) -> Option<String> {
    let id = id.to_owned();
    db.read(move |c| {
        tting_task_manager_db::scalar(c, "SELECT draft FROM chat_sessions WHERE id = ?1", [&id])
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn cut_off_answers_delegated_work_and_made_files() {
    if !tting_task_manager_platform::runs_shebang_scripts() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let db = ctx.app_sqlite().unwrap().clone();
    let eng = engine(&ctx);
    let fake = repo_root().join("src/modules/chat/tests/fixtures/fake_claude.py");
    set_env("TTING_TASK_MANAGER_CLAUDE_BIN", fake.to_str().unwrap());
    let stdin_log = tmp.path().join("stdin.log");
    set_env("FAKE_STDIN_LOG", stdin_log.to_str().unwrap());
    let rpc = tting_task_manager_chat::rpc(ctx.clone());
    let room = || tting_task_manager_chat::create_room(&ctx, None, Some(MODEL), None, None);

    // 1. 쓰던 글은 답이 끝나기 전에 저장되고, 멈추면 지워진다
    let slow = script(
        tmp.path(),
        "slow.jsonl",
        &[init(), delta("반쯤 쓴 답"), result("")],
    );
    set_env("FAKE_FIXTURE", slow.to_str().unwrap());
    set_env("FAKE_HANG", "1");
    let a = room().await.unwrap();
    eng.send(&a.id, "재고 표를 정리해 줘", json!({}))
        .await
        .unwrap();
    until("draft saved", || async {
        draft_of(&db, &a.id).await.as_deref() == Some("반쯤 쓴 답")
    })
    .await;
    eng.stop(&a.id);
    until("stopped turn leaves no draft", || async {
        draft_of(&db, &a.id).await.is_none()
    })
    .await;
    assert_eq!(restart(&ctx).await, 0, "멈춘 답은 끊긴 것이 아니다");

    // 2. 앱이 꺼져 끊긴 답: 쓰던 글이 남고, 같은 물음을 다시 보내 스스로 이어 간다
    set_env("FAKE_HANG", "0");
    let plain = script(
        tmp.path(),
        "plain.jsonl",
        &[init(), said("다 정리했어요"), result("")],
    );
    set_env("FAKE_FIXTURE", plain.to_str().unwrap());
    // 답을 쓰는 사이에 한 말과 돌아온 맡긴 일의 답은 그 뒤에 쓴 문단보다 앞에 있어도 잃지 않는다
    for (role, text, meta) in [
        ("user", "단위는 상자로", json!({})),
        ("user", "창고 조사 끝", json!({"auto": "delegated"})),
        ("assistant", "먼저 표를 읽었어요", json!({})),
    ] {
        store::add_message(&db, &a.id, role, Some(text), meta)
            .await
            .unwrap();
    }
    cut(&db, &a.id, 1, "반쯤 쓴 답", 0).await;
    assert_eq!(restart(&ctx).await, 1);
    idle(&ctx, &db, &a.id).await;
    let msgs = store::messages(&db, &a.id, None, 50).await.unwrap();
    let half = msgs.iter().find(|m| m.meta["interrupted"] == true).unwrap();
    assert_eq!(half.text.as_deref(), Some("반쯤 쓴 답"));
    let auto = msgs.iter().find(|m| m.meta["auto"] == "resume").unwrap();
    let asked = auto.text.as_deref().unwrap();
    for text in [
        "재고 표를 정리해 줘",
        "단위는 상자로",
        "창고 조사 끝",
        "반쯤 쓴 답",
    ] {
        assert!(asked.contains(text), "{asked}");
    }
    assert_eq!(msgs.last().unwrap().text.as_deref(), Some("다 정리했어요"));
    assert!(
        store::get(&db, &a.id)
            .await
            .unwrap()
            .interrupted_at
            .is_none()
    );

    // 3. 거듭 끊기면 멈추고 사람을 기다린다. 「그대로 두기」 는 표시를 지운다
    cut(&db, &a.id, 1, "", 3).await;
    assert_eq!(restart(&ctx).await, 0);
    assert!(
        store::get(&db, &a.id)
            .await
            .unwrap()
            .interrupted_at
            .is_some()
    );
    rpc.call("chat.leave_interrupted", json!({"session": a.id}))
        .await
        .unwrap();
    assert!(
        store::get(&db, &a.id)
            .await
            .unwrap()
            .interrupted_at
            .is_none()
    );

    // 켠 직후 새로 한 말은 끊긴 답이 아니고, 같은 답을 두 번 이어 가지 않는다
    cut(&db, &a.id, 1, "", 0).await;
    let ids = eng.settle().await.unwrap();
    let before = store::messages(&db, &a.id, None, 50).await.unwrap().len();
    set_env("FAKE_HANG", "1");
    eng.stop(&a.id);
    eng.send(&a.id, "그건 됐고 합계만", json!({}))
        .await
        .unwrap();
    assert_eq!(eng.recover(ids).await.unwrap(), 0);
    let resume = || rpc.call("chat.resume", json!({"session": a.id}));
    resume().await.unwrap();
    let now = store::messages(&db, &a.id, None, 50).await.unwrap();
    assert!(
        now[before..].iter().all(|m| m.meta["auto"] != "resume"),
        "{now:?}"
    );
    eng.stop(&a.id);
    set_env("FAKE_HANG", "0");

    // 엔진이 답을 쓰다 죽으면 쓰던 글이 남고 「다시 답 받기」 를 기다린다
    let dying = script(
        tmp.path(),
        "dying.jsonl",
        &[init(), delta("여기까지 쓰다"), result("")],
    );
    set_env("FAKE_FIXTURE", dying.to_str().unwrap());
    set_env("FAKE_DIE", "1");
    let d = room().await.unwrap();
    eng.send(&d.id, "요약해 줘", json!({})).await.unwrap();
    until("the failed answer waits for me", || async {
        let s = store::get(&db, &d.id).await.unwrap();
        s.interrupted_at.is_some() && !eng.is_busy(&d.id)
    })
    .await;
    set_env("FAKE_DIE", "0");
    set_env("FAKE_FIXTURE", plain.to_str().unwrap());
    rpc.call("chat.resume", json!({"session": d.id}))
        .await
        .unwrap();
    idle(&ctx, &db, &d.id).await;
    let msgs = store::messages(&db, &d.id, None, 50).await.unwrap();
    assert!(
        msgs.iter()
            .any(|m| m.meta["interrupted"] == true && m.text.as_deref() == Some("여기까지 쓰다"))
    );
    let auto = msgs.iter().find(|m| m.meta["auto"] == "resume").unwrap();
    assert!(auto.text.as_deref().unwrap().contains("요약해 줘"));

    // CLI 를 업데이트하는 동안 죽은 답은 실패로 적지 않고, 업데이트가 끝나면 스스로 이어 간다
    set_env("FAKE_FIXTURE", dying.to_str().unwrap());
    set_env("FAKE_DIE", "1");
    eng.begin_update(Engine::Claude);
    let u = room().await.unwrap();
    let mut events = ctx.events.subscribe();
    eng.send(&u.id, "표로 정리해 줘", json!({})).await.unwrap();
    until("the cli ended", || {
        let mut closed = false;
        while let Ok(e) = events.try_recv() {
            closed |= e.data["type"] == "closed" && e.data["sessionId"] == u.id;
        }
        async move { closed }
    })
    .await;
    let left = store::get(&db, &u.id).await.unwrap();
    assert!(left.interrupted_at.is_none(), "답을 기다리는 채로 둔다");
    set_env("FAKE_DIE", "0");
    set_env("FAKE_FIXTURE", plain.to_str().unwrap());
    assert_eq!(eng.end_update(Engine::Claude).await, 1);
    idle(&ctx, &db, &u.id).await;
    let msgs = store::messages(&db, &u.id, None, 50).await.unwrap();
    assert!(msgs.iter().all(|m| m.meta["is_error"] != true));
    let auto = msgs.iter().find(|m| m.meta["auto"] == "resume").unwrap();
    assert!(auto.text.as_deref().unwrap().contains("표로 정리해 줘"));
    assert_eq!(eng.end_update(Engine::Claude).await, 0);

    // 4. 맡긴 일 넷: 모두 끝나야 답을 모아 한 번만 전한다
    let mut reg = ToolRegistry::new("tting-task-manager", &["app-sessions/app-mcp-tools-chat"]);
    tting_task_manager_chat::tools(ctx.clone(), &mut reg).unwrap();
    let parent = room().await.unwrap();
    let topic = rpc
        .call("chat.save_topic", json!({"title": "가을 행사"}))
        .await
        .unwrap();
    rpc.call(
        "chat.set_topic",
        json!({"session": parent.id, "topic": topic["id"]}),
    )
    .await
    .unwrap();
    let go = tmp.path().join("go");
    set_env("FAKE_WAIT_FILE", go.to_str().unwrap());
    let as_parent = || ToolCtx {
        session_id: Some(parent.id.clone()),
        ..Default::default()
    };
    for title in ["가격 조사", "장소 조사", "음식 조사", "사회자 조사"] {
        let args = json!({"title": title, "message": format!("{title}를 해 줘"), "role": "조사"});
        reg.call("delegate", args, as_parent()).await.unwrap();
    }
    let rooms = rpc
        .call("chat.rooms", json!({"kind": "app"}))
        .await
        .unwrap();
    let children: Vec<&Value> = rooms["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["parent_session_id"] == json!(parent.id))
        .collect();
    assert_eq!(children.len(), 4, "동시에 맡기는 수에 한도가 없다");
    assert!(
        children
            .iter()
            .all(|c| c["topic_id"] == topic["id"] && c["role"] == "조사")
    );
    let child = children[0]["id"].as_str().unwrap().to_owned();
    let as_child = || ToolCtx {
        session_id: Some(child.clone()),
        ..Default::default()
    };
    let deeper = reg
        .call(
            "delegate",
            json!({"title": "할인 조사", "message": "할인을 알아봐 줘"}),
            as_child(),
        )
        .await
        .unwrap()
        .result["session"]
        .as_str()
        .unwrap()
        .to_owned();
    let deep = store::get(&db, &deeper).await.unwrap();
    assert_eq!(deep.parent_session_id.as_deref(), Some(child.as_str()));
    assert_eq!(json!(deep.topic_id), topic["id"]);
    assert!(
        store::messages(&db, &parent.id, None, 50)
            .await
            .unwrap()
            .is_empty(),
        "아직 하고 있는 일은 전하지 않는다"
    );
    std::fs::write(&go, "").unwrap();
    idle(&ctx, &db, &parent.id).await;
    let msgs = store::messages(&db, &parent.id, None, 50).await.unwrap();
    let told: Vec<_> = msgs.iter().filter(|m| m.role == "user").collect();
    assert_eq!(told.len(), 1, "답은 한 번에 전한다");
    assert_eq!(told[0].meta["auto"], "delegated");
    assert_eq!(told[0].meta["children"].as_array().unwrap().len(), 4);
    let msgs = store::messages(&db, &child, None, 50).await.unwrap();
    let from_below = msgs.iter().position(|m| m.meta["auto"] == "delegated");
    assert!(
        msgs[from_below.unwrap()..]
            .iter()
            .any(|m| m.role == "assistant"),
        "아래 답을 받은 뒤 다시 답했다"
    );
    let reported = |id: &str| {
        let id = id.to_owned();
        db.read(move |c| {
            tting_task_manager_db::scalar::<bool, _>(
                c,
                "SELECT reported_at IS NOT NULL FROM chat_sessions WHERE id = ?1",
                [&id],
            )
        })
    };
    assert!(reported(&child).await.unwrap() && reported(&deeper).await.unwrap());
    let text = told[0].text.as_deref().unwrap();
    assert!(
        text.contains("가격 조사") && text.contains("장소 조사") && text.contains("다 정리했어요")
    );

    // 맡긴 일을 하는 사이 계정을 바꾸면 쓰다 만 답이 아니라 이어서 끝낸 답을 전한다
    std::fs::remove_file(&go).unwrap();
    let args = json!({"title": "날씨 조사", "message": "날씨를 알아봐 줘"});
    reg.call("delegate", args, as_parent()).await.unwrap();
    let told = || async {
        let msgs = store::messages(&db, &parent.id, None, 50).await.unwrap();
        msgs.iter()
            .filter(|m| m.meta["auto"] == "delegated")
            .count()
    };
    let held = eng.hold().await;
    assert!(!held.is_empty());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(told().await, 1, "옮기는 동안은 끝난 것이 아니다");
    eng.resume_after_switch(&held, "이어서 해 줘").await;
    std::fs::write(&go, "").unwrap();
    until("the finished answer is told", || async {
        told().await == 2
    })
    .await;
    idle(&ctx, &db, &parent.id).await;

    // 끊긴 일을 그대로 두면 먼저 끝난 형제의 답도 함께 전한다
    std::fs::remove_file(&go).unwrap();
    for title in ["숙소 조사", "교통 조사"] {
        let args = json!({"title": title, "message": title});
        reg.call("delegate", args, as_parent()).await.unwrap();
    }
    let open = store::list(
        &db,
        &store::RoomFilter {
            kind: Some("app".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let id_of = |title: &str| {
        open.iter()
            .find(|s| s.title.as_deref() == Some(title))
            .unwrap()
            .id
            .clone()
    };
    let (stay, traffic) = (id_of("숙소 조사"), id_of("교통 조사"));
    cut(&db, &traffic, 1, "", 3).await;
    let waiting = eng.settle().await.unwrap();
    assert!(!waiting.contains(&traffic));
    std::fs::write(&go, "").unwrap();
    until("the parent hears about both", || async {
        let _ = rpc
            .call("chat.leave_interrupted", json!({"session": traffic}))
            .await;
        told().await >= 3
    })
    .await;
    idle(&ctx, &db, &stay).await;

    // 5. 대화가 만든 파일
    let made = tmp.path().join("시장 조사.md");
    std::fs::write(&made, "# 시장\n").unwrap();
    let write = script(
        tmp.path(),
        "write.jsonl",
        &[
            init(),
            json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "w1", "name": "Write", "input": {"file_path": made, "content": "# 시장\n"}}]}, "parent_tool_use_id": null}),
            json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "w1", "content": format!("File created successfully at: {}", made.display()), "is_error": false}]}, "parent_tool_use_id": null}),
            said("만들었어요"),
            result(""),
        ],
    );
    set_env("FAKE_FIXTURE", write.to_str().unwrap());
    let w = room().await.unwrap();
    eng.send(&w.id, "문서로 써 줘", json!({})).await.unwrap();
    idle(&ctx, &db, &w.id).await;
    let kept: i64 = db
        .read(|c| tting_task_manager_db::scalar(c, "SELECT count(*) FROM chat_files", []))
        .await
        .unwrap();
    assert_eq!(kept, 1, "파일을 쓰자마자 남는다");
    let files = rpc
        .call("chat.files", json!({"session": w.id}))
        .await
        .unwrap();
    let files = files["items"].as_array().unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["name"], "시장 조사.md");
    assert_eq!(files[0]["kind"], "doc");
    assert_eq!(files[0]["created"], true);
    let one = rpc
        .call("chat.file", json!({"id": files[0]["id"]}))
        .await
        .unwrap();
    assert_eq!(one["text"], "# 시장\n");

    let (chart, table) = (tmp.path().join("chart.png"), tmp.path().join("표 정리.csv"));
    let ran = script(
        tmp.path(),
        "ran.jsonl",
        &[
            init(),
            json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "b1", "name": "Bash", "input": {"command": format!("cd {} && ./draw.sh --out=chart.png", tmp.path().display())}}]}, "parent_tool_use_id": null}),
            json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "b1", "content": format!("saved: {}", table.display()), "is_error": false}]}, "parent_tool_use_id": null}),
            said("그렸어요"),
            result(""),
        ],
    );
    set_env("FAKE_FIXTURE", ran.to_str().unwrap());
    std::fs::write(&chart, "png").unwrap();
    std::fs::write(&table, "a,b\n").unwrap();
    let b = room().await.unwrap();
    eng.send(&b.id, "그림으로 그려 줘", json!({}))
        .await
        .unwrap();
    let names = || async {
        let v = rpc
            .call("chat.files", json!({"session": b.id}))
            .await
            .unwrap();
        let mut names: Vec<String> = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["name"].as_str().unwrap().to_owned())
            .collect();
        names.sort();
        names
    };
    until("files of the command are found", || async {
        names().await == ["chart.png", "표 정리.csv"]
    })
    .await;
    idle(&ctx, &db, &b.id).await;

    rpc.call("chat.delete", json!({"session": parent.id}))
        .await
        .unwrap();
    for id in [&child, &deeper] {
        assert!(store::get(&db, id).await.unwrap().deleted_at.is_some());
    }

    for id in [&a.id, &d.id, &w.id, &b.id] {
        eng.stop(id);
    }
}
