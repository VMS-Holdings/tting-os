//! 화면 도구와 `assistant.*` RPC. 대화를 실제로 보내는 길은 chat 크레이트의 엔진 시험이 본다.

use serde_json::json;
use tting_os_mcp::{ToolCtx, ToolRegistry};
use tting_os_testkit::TestCtx;

const SKILLS: [&str; 1] = ["app-sessions/app-mcp-tools-screen"];

#[tokio::test]
async fn screen_tools_tell_and_open_the_screen() {
    let t = TestCtx::new("{}");
    let c = t.ctx.clone();
    let mut reg = ToolRegistry::new("tting-os", &SKILLS);
    tting_os_assistant::tools(c.clone(), &mut reg).unwrap();
    let mut names = reg.names();
    names.sort();
    assert_eq!(names, ["current_screen", "open_screen"]);

    let unknown = reg
        .call("current_screen", json!({}), ToolCtx::default())
        .await
        .unwrap();
    assert!(unknown.result["screen"].is_null());

    let rpc = tting_os_assistant::rpc(c.clone());
    rpc.call(
        "assistant.screen",
        json!({"screen": {"screen": "settings", "tab": "models"}}),
    )
    .await
    .unwrap();
    let now = reg
        .call("current_screen", json!({}), ToolCtx::default())
        .await
        .unwrap();
    assert_eq!(
        now.result["screen"],
        json!({"screen": "settings", "tab": "models"})
    );
    assert!(now.summary.contains("settings"));

    let mut events = c.events.subscribe();
    let out = reg
        .call(
            "open_screen",
            json!({"screen": "settings", "tab": " assistant ", "task": ""}),
            ToolCtx::default(),
        )
        .await
        .unwrap();
    let route = json!({"screen": "settings", "tab": "assistant"});
    assert_eq!(out.result["route"], route);
    let ev = events.recv().await.unwrap();
    assert_eq!(
        (ev.kind.as_str(), &ev.data["route"]),
        ("open_screen", &route)
    );

    assert!(
        reg.call(
            "open_screen",
            json!({"screen": "nowhere"}),
            ToolCtx::default()
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn only_an_assistant_conversation_can_be_continued() {
    let t = TestCtx::sqlite("{}").await;
    let rpc = tting_os_assistant::rpc(t.ctx.clone());
    let err = rpc
        .call(
            "assistant.send",
            json!({"session": "S-NOT-OURS", "text": "open settings"}),
        )
        .await
        .unwrap_err();
    assert!(err.to_string().contains("not an assistant conversation"));
}
