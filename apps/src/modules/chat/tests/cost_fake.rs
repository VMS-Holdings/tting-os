//! 대화에 적는 비용이 CLI 가 남긴 누적과 같은지, 멈추고 이어 띄우는 동안 가짜 `claude` 로 본다. 환경 변수를 바꾸므로 한 함수에서 차례로 돈다.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_chat::{engine, store};
use tting_task_manager_testkit::{TestCtx, repo_root};

fn set_env(k: &str, v: &Path) {
    // SAFETY: 이 파일의 시험은 하나라 다른 스레드가 같이 읽지 않는다
    unsafe { std::env::set_var(k, v) };
}

/// CLI 들이 기록 파일에 남긴 누적.
fn recorded(path: &Path) -> Vec<f64> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["totalCostUSD"].as_f64())
        .map(Option::unwrap)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_costs_what_its_clis_recorded() {
    if !tting_task_manager_platform::runs_shebang_scripts() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join(".claude/projects/-w");
    std::fs::create_dir_all(&project).unwrap();
    let lines = |name: &str, end: Value| {
        let init = json!({"type": "system", "subtype": "init", "session_id": "x"});
        let p = tmp.path().join(name);
        std::fs::write(&p, format!("{init}\n{end}")).unwrap();
        p
    };
    let fixture = lines(
        "turn.jsonl",
        json!({"type": "result", "subtype": "success", "is_error": false, "result": "됐어요"}),
    );
    set_env("TTING_TASK_MANAGER_AGENT_HOME", tmp.path());
    set_env("FAKE_COST_DIR", &project);
    set_env("FAKE_FIXTURE", &fixture);
    let said = tmp.path().join("stdin.log");
    set_env("FAKE_STDIN_LOG", &said);
    set_env(
        "TTING_TASK_MANAGER_CLAUDE_BIN",
        &repo_root().join("src/modules/chat/tests/fixtures/fake_claude.py"),
    );

    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let db = ctx.app_sqlite().unwrap().clone();
    let eng = engine(&ctx);
    let model = Some("claude-haiku-5-5");
    let room = tting_task_manager_chat::create_room(&ctx, None, model, None, None)
        .await
        .unwrap();
    let record = project.join(format!("{}.jsonl", room.claude_session_id));
    let cost = async || store::get(&db, &room.id).await.unwrap().cost_usd;
    // 턴을 끝까지 듣거나(`hang` 0), CLI 가 말을 받은 데까지만 간다
    let ask = async |hang: &str| {
        set_env("FAKE_HANG", Path::new(hang));
        let heard = || std::fs::read_to_string(&said).map_or(0, |t| t.lines().count());
        let before = (heard(), store::get(&db, &room.id).await.unwrap().turns);
        eng.send(&room.id, "표를 정리해 줘", json!({}))
            .await
            .unwrap();
        for _ in 0..400 {
            let turns = store::get(&db, &room.id).await.unwrap().turns;
            if heard() > before.0 && (hang == "1" || turns > before.1) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the turn did not get there");
    };

    // 끝난 턴 하나, 그리고 다음 턴 중간에 멈춘다
    ask("0").await;
    assert_eq!(cost().await, 1.0);
    eng.cut_and_wait(&room.id).await;
    ask("1").await;
    eng.cut_and_wait(&room.id).await;
    assert_eq!(recorded(&record), [1.0, 2.0]);
    assert_eq!(cost().await, 2.0, "멈춘 턴의 비용도 더한다");

    // 이어 띄운 CLI 는 앞 누적에서 센다: 그것을 또 더하지 않는다
    ask("0").await;
    assert_eq!(cost().await, 3.0);
    eng.cut_and_wait(&room.id).await;
    assert_eq!(cost().await, 3.0);

    // 앱과 함께 꺼져 끝을 듣지 못한 CLI 의 비용은 다음에 띄울 때 더한다
    std::fs::write(
        &record,
        json!({"type": "cost-state", "totalCostUSD": 7.0}).to_string() + "\n",
    )
    .unwrap();
    ask("0").await;
    assert_eq!(cost().await, 8.0);
    eng.cut_and_wait(&room.id).await;
    assert_eq!(recorded(&record), [7.0, 8.0]);
}
