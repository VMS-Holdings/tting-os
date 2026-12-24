//! 첨부: 조각으로 받기 · 할 일과 대화에 묶기 · 모델에게 넘기는 모양 · 지우기.
//! 환경 변수를 바꾸므로 엔진을 쓰는 시험은 하나다.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use tting_task_manager_chat::{engine, rpc};
use tting_task_manager_db::{exec, scalar};
use tting_task_manager_testkit::{TestCtx, repo_root};

/// 1×1 PNG
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

async fn call(t: &TestCtx, method: &str, args: Value) -> Value {
    rpc(t.ctx.clone()).call(method, args).await.unwrap()
}

async fn put(t: &TestCtx, name: &str, mime: &str, parts: &[&[u8]]) -> String {
    let (mut id, mut offset) = (Value::Null, 0);
    for p in parts {
        let f = call(
            t,
            "files.put",
            json!({"id": id, "name": name, "mime": mime, "offset": offset, "data": STANDARD.encode(p)}),
        )
        .await;
        offset += p.len();
        assert_eq!(f["size"], offset);
        id = f["id"].clone();
    }
    id.as_str().unwrap().to_string()
}

async fn task(t: &TestCtx, id: &str) {
    let id = id.to_string();
    t.ctx
        .app_sqlite()
        .unwrap()
        .write(move |tx| {
            exec(
                tx,
                "INSERT INTO items (id, kind, title, source, source_id, workspace) VALUES (?1, 'task', 't', 'manual', ?1, 'default')",
                [&id],
            )
            .map(|_| ())
        })
        .await
        .unwrap();
}

async fn names(t: &TestCtx, args: Value) -> Vec<String> {
    call(t, "files.list", args).await["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn pieces_join_into_one_file_and_deleting_removes_the_copy() {
    let t = TestCtx::sqlite("{}").await;
    task(&t, "T1").await;
    let id = put(&t, "../정산표.xlsx", "", &[b"first ", b"second"]).await;
    let path = call(&t, "files.path", json!({"id": id})).await["path"].clone();
    let path = std::path::PathBuf::from(path.as_str().unwrap());
    assert_eq!(
        path,
        t.ctx
            .paths
            .data_dir()
            .join("files")
            .join(&id)
            .join("정산표.xlsx")
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"first second");
    assert!(
        names(&t, json!({"task": "#T1"})).await.is_empty(),
        "보내기 전에는 할 일에 없다"
    );

    let r = rpc(t.ctx.clone());
    let wrong = json!({"id": id, "offset": 3, "data": STANDARD.encode("x")});
    assert!(
        r.call("files.put", wrong).await.is_err(),
        "빠진 조각은 받지 않는다"
    );

    call(&t, "files.attach", json!({"task": "#T1", "files": [id]})).await;
    assert_eq!(names(&t, json!({"task": "#T1"})).await, ["정산표.xlsx"]);
    let more = json!({"id": id, "offset": 12, "data": STANDARD.encode("x")});
    assert!(
        r.call("files.put", more).await.is_err(),
        "붙인 파일은 바뀌지 않는다"
    );
    task(&t, "T2").await;
    assert!(
        r.call("files.attach", json!({"task": "#T2", "files": [id]}))
            .await
            .is_err()
    );

    call(&t, "files.remove", json!({"id": id})).await;
    assert!(!path.parent().unwrap().exists());
    assert!(r.call("files.path", json!({"id": id})).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn pictures_go_as_they_are_and_the_rest_as_paths() {
    if !tting_task_manager_platform::runs_shebang_scripts() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let t = TestCtx::sqlite("{}").await;
    task(&t, "T1").await;
    let stdin = tmp.path().join("stdin.log");
    let fixture = tmp.path().join("reply.jsonl");
    std::fs::write(&fixture, json!({"type":"result","subtype":"success","is_error":false,"result":"ok","total_cost_usd":0.0}).to_string()).unwrap();
    let fake = repo_root().join("src/modules/chat/tests/fixtures/fake_claude.py");
    // SAFETY: 이 파일에서 환경 변수를 읽는 시험은 하나다
    unsafe {
        std::env::set_var("TTING_TASK_MANAGER_CLAUDE_BIN", fake);
        std::env::set_var("FAKE_FIXTURE", &fixture);
        std::env::set_var("FAKE_STDIN_LOG", &stdin);
    }
    let png = STANDARD.decode(PNG).unwrap();
    let shot = put(&t, "shot.png", "image/png", &[&png]).await;
    let sheet = put(&t, "q1.xlsx", "", &[b"cells"]).await;
    let s = call(
        &t,
        "chat.create",
        json!({"task": "#T1", "model": "claude-haiku-5-5"}),
    )
    .await;
    let sid = s["id"].as_str().unwrap().to_string();
    call(
        &t,
        "chat.send",
        json!({"session": sid, "text": "이 표를 봐 줘", "files": [shot, sheet]}),
    )
    .await;

    let mut line = String::new();
    for _ in 0..100 {
        line = std::fs::read_to_string(&stdin).unwrap_or_default();
        if !line.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let sent: Value = serde_json::from_str(line.lines().next().unwrap()).unwrap();
    let blocks = sent["message"]["content"].as_array().unwrap();
    assert_eq!(blocks.len(), 2);
    assert_eq!(
        blocks[0]["source"],
        json!({"type": "base64", "media_type": "image/png", "data": PNG})
    );
    let text = blocks[1]["text"].as_str().unwrap();
    assert!(
        text.starts_with("이 표를 봐 줘\n\n[Files the user attached"),
        "{text}"
    );
    assert!(
        text.contains("shot.png (image/png, 70 B, shown above)"),
        "{text}"
    );
    assert!(
        text.contains(&format!("{sheet}/q1.xlsx (application/octet-stream, 5 B)")),
        "{text}"
    );

    let m = call(&t, "chat.messages", json!({"session": sid})).await["items"][0].clone();
    assert_eq!(m["text"], "이 표를 봐 줘");
    assert_eq!(
        m["meta"]["files"][0],
        json!({"id": shot, "name": "shot.png", "mime": "image/png", "size": 70, "inline": true})
    );
    assert_eq!(m["meta"]["files"][1]["inline"], false);
    assert_eq!(
        names(&t, json!({"task": "#T1"})).await,
        ["shot.png", "q1.xlsx"]
    );
    assert_eq!(names(&t, json!({"session": sid})).await.len(), 2);

    // 알릴 글은 다음 메시지 앞에 한 번만 붙고, 대화에는 내가 쓴 말만 남는다
    let db = t.ctx.app_sqlite().unwrap();
    tting_task_manager_chat::store::set_tell_next(db, &sid, Some("목표가 바뀌었다"))
        .await
        .unwrap();
    for (n, text, want) in [
        (2, "이어서 해 줘", "목표가 바뀌었다\n\n---\n\n이어서 해 줘"),
        (3, "하나 더", "하나 더"),
    ] {
        call(&t, "chat.send", json!({"session": sid, "text": text})).await;
        let mut lines = vec![];
        for _ in 0..200 {
            let log = std::fs::read_to_string(&stdin).unwrap_or_default();
            lines = log.lines().map(str::to_owned).collect();
            if lines.len() >= n {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let sent: Value = serde_json::from_str(&lines[n - 1]).unwrap();
        let content = &sent["message"]["content"];
        let said = content.as_str().or(content[0]["text"].as_str());
        assert_eq!(said, Some(want));
    }
    let said = call(&t, "chat.messages", json!({"session": sid})).await;
    assert!(!said.to_string().contains("목표가 바뀌었다"), "{said}");

    // 「해결 시도하기」: 로그를 가려 담은 새 일반 대화를 만들고, 보낼 때까지 시작하지 않는다
    let logs = t.ctx.paths.logs_dir();
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(
        logs.join("server.log"),
        "2026-12-24T10:00:00Z  INFO tick\n2026-12-24T10:00:01Z  WARN sync failed account=mina@brightmart.example error=unavailable: mail box is locked\n",
    )
    .unwrap();
    let help = call(
        &t,
        "chat.error_help",
        json!({"text": "연결할 수 없어요", "failures": [
            {"method": "mail.sync", "message": "mail box is locked", "at": "2026-12-24T10:00:01Z"},
        ]}),
    )
    .await;
    assert_eq!(help["session"]["task_id"], Value::Null);
    assert_eq!(help["log"][0]["file"], "server.log");
    assert_eq!(
        help["log"][0]["lines"][1],
        "2026-12-24T10:00:01Z  WARN sync failed account=[email] error=unavailable: mail box is locked"
    );
    let room = help["session"]["id"].as_str().unwrap();
    let before = call(&t, "chat.messages", json!({"session": room})).await;
    assert_eq!(before["items"], json!([]));
    let room = room.to_string();
    let rules: Option<String> = db
        .read(move |c| {
            tting_task_manager_db::scalar(
                c,
                "SELECT tell_next FROM chat_sessions WHERE id = ?1",
                [room],
            )
        })
        .await
        .unwrap();
    assert!(rules.unwrap().starts_with("[Error help]"));

    // 글 없이 파일만 보낼 수 있고, 빈 말은 보내지 않는다
    let only = put(&t, "memo.m4a", "audio/mp4", &[b"sound"]).await;
    let free = call(&t, "chat.create", json!({"model": "claude-haiku-5-5"})).await["id"].clone();
    call(&t, "chat.send", json!({"session": free, "files": [only]})).await;
    let title = call(&t, "chat.room", json!({"session": free})).await["title"].clone();
    assert_eq!(title, "memo.m4a");
    assert!(
        rpc(t.ctx.clone())
            .call("chat.send", json!({"session": free, "text": "  "}))
            .await
            .is_err()
    );

    // 대화를 지우면 그 첨부의 사본도 지운다. 할 일에 붙은 것은 남는다
    call(&t, "chat.delete", json!({"session": free})).await;
    call(&t, "chat.delete", json!({"session": sid})).await;
    let left: i64 = t
        .ctx
        .app_sqlite()
        .unwrap()
        .read(|c| scalar(c, "SELECT count(*) FROM files", []))
        .await
        .unwrap();
    assert_eq!(left, 2);
    assert_eq!(
        std::fs::read_dir(t.ctx.paths.files_dir()).unwrap().count(),
        2
    );
    for id in engine(&t.ctx).processes() {
        engine(&t.ctx).stop(&id.session);
    }
}
