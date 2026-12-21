//! 지우면 돌던 엔진 프로세스가 실제로 멈춘다. 가짜 `claude` 를 띄운다. 환경 변수를 바꾸므로 한 함수에서 차례로 돈다.

use std::time::Duration;

use serde_json::json;
use tting_task_manager_chat::{create_room, engine, store};
use tting_task_manager_runs::{NewRun, model, service};
use tting_task_manager_testkit::{TestCtx, repo_root};

fn set_env(k: &str, v: &str) {
    // SAFETY: 이 파일의 시험은 하나라 다른 스레드가 같이 읽지 않는다
    unsafe { std::env::set_var(k, v) };
}

#[tokio::test(flavor = "multi_thread")]
async fn deleting_stops_the_running_answers() {
    if !tting_task_manager_platform::runs_shebang_scripts() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let script = tmp.path().join("hang.jsonl");
    let lines = [
        json!({"type": "system", "subtype": "init", "session_id": "x"}),
        json!({"type": "result", "subtype": "success", "is_error": false, "result": "끝", "total_cost_usd": 0.0}),
    ];
    std::fs::write(&script, lines.map(|l| l.to_string()).join("\n")).unwrap();
    let fake = repo_root().join("src/modules/chat/tests/fixtures/fake_claude.py");
    set_env("TTING_TASK_MANAGER_CLAUDE_BIN", fake.to_str().unwrap());
    set_env("FAKE_FIXTURE", script.to_str().unwrap());
    set_env("FAKE_HANG", "1");

    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let db = ctx.app_sqlite().unwrap().clone();
    let app = tting_task_manager_app::rpc(ctx.clone());
    let runs = tting_task_manager_runs::rpc(ctx.clone());
    let made = app.call("app.capture", json!({"title": "캐시 점검"})).await;
    let task = made.unwrap()["ref"].clone();
    let (svc, eng) = (service(&ctx), engine(&ctx));

    let model_id = Some("claude-haiku-5-5");
    let room = create_room(&ctx, task.as_str(), model_id, None, None)
        .await
        .unwrap();
    let free = create_room(&ctx, None, model_id, None, None).await.unwrap();
    for id in [&room.id, &free.id] {
        eng.send(id, "안녕", json!({})).await.unwrap();
    }
    let mut started = Vec::new();
    for note in ["TTL 을 5분으로", "설정 화면"] {
        let id = tting_task_manager_base::refs::parse_ref(task.as_str().unwrap()).unwrap();
        let n = NewRun {
            task_id: id,
            note: note.into(),
            model: model_id.map(String::from),
            origin: "app".into(),
            ..Default::default()
        };
        let run = model::insert(&db, &n).await.unwrap();
        svc.tick().await.unwrap();
        started.push(model::get(&db, &run.id).await.unwrap());
    }
    let sid = |i: usize| started[i].session_id.clone().unwrap();
    for id in [&room.id, &free.id, &sid(0), &sid(1)] {
        assert!(eng.is_busy(id), "답하는 중이다");
    }

    let one = json!({"run": started[0].id});
    runs.call("runs.delete", one).await.unwrap();
    assert!(!eng.is_busy(&sid(0)));
    assert!(
        eng.is_busy(&sid(1)) && eng.is_busy(&room.id),
        "다른 것은 돈다"
    );

    app.call("app.delete", json!({"ref": task})).await.unwrap();
    assert!(!eng.is_busy(&sid(1)) && !eng.is_busy(&room.id));
    assert!(eng.is_busy(&free.id), "이 할 일의 것이 아닌 대화는 돈다");
    for id in [&room.id, &sid(1)] {
        assert!(eng.send(id, "더 해 줘", json!({})).await.is_err());
        assert!(!eng.is_busy(id));
    }

    app.call("app.undo", json!({"ref": task})).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        !eng.is_busy(&sid(1)) && !eng.is_busy(&room.id),
        "다시 돌지 않는다"
    );
    assert_eq!(
        model::get(&db, &started[1].id).await.unwrap().state,
        "stopped"
    );
    assert!(
        store::get(&db, &room.id)
            .await
            .unwrap()
            .deleted_at
            .is_none()
    );
    eng.stop(&free.id);
}
