//! 작업 설계 설정: 영역 · 역할을 config.yml 과 스킬 사본에 쓰고 다시 읽는다 (DB 없음).

use serde_json::{Value, json};
use tting_task_manager_server_kit::Rpc;
use tting_task_manager_testkit::TestCtx;

async fn set_area(r: &Rpc, a: Value) -> Result<Value, tting_task_manager_base::AppError> {
    r.call("agents.set_area", a).await
}

async fn save_role(r: &Rpc, a: Value) -> Result<Value, tting_task_manager_base::AppError> {
    r.call("agents.save_role", a).await
}

async fn delete_role(r: &Rpc, name: &str) -> Result<Value, tting_task_manager_base::AppError> {
    r.call("agents.delete_role", json!({ "name": name })).await
}

#[tokio::test]
async fn areas_and_roles_round_trip() {
    let t = TestCtx::new("{}");
    let ctx = t.ctx.clone();
    let r = tting_task_manager_chat::rpc(ctx.clone());
    let v = set_area(
        &r,
        json!({"area": "task_chat", "model": "claude-haiku-5-5", "effort": "high", "ask": ["Bash", "Edit"], "deny": ["Bash", "WebFetch"]}),
    )
    .await
    .unwrap();
    let a = &v["areas"]["task_chat"];
    assert_eq!(a["model"], "claude-haiku-5-5");
    assert_eq!(a["follows"], false);
    assert_eq!(a["effort"], "high");
    // 막은 도구는 승인 목록에서 빠진다
    assert_eq!(a["ask"], json!(["Edit"]));
    assert_eq!(a["deny"], json!(["Bash", "WebFetch"]));
    assert_eq!(ctx.config().work.task_chat.deny, vec!["Bash", "WebFetch"]);
    // 비우면 일반 대화 모델을 따른다
    let v = set_area(&r, json!({"area": "task_chat", "model": "", "effort": ""}))
        .await
        .unwrap();
    assert_eq!(v["areas"]["task_chat"]["follows"], true);
    assert_eq!(
        v["areas"]["task_chat"]["model"],
        v["areas"]["chat"]["model"]
    );
    assert!(
        set_area(&r, json!({"area": "chat", "model": ""}))
            .await
            .is_err(),
        "일반 대화 모델은 비울 수 없다"
    );
    // 내 역할: 지침은 스킬 사본, 나머지는 config.yml
    assert!(
        save_role(&r, json!({"name": "reviewer"})).await.is_err(),
        "새 역할은 지침이 필요"
    );
    let v = save_role(
        &r,
        json!({"name": "reviewer", "title": "리뷰어", "effort": "max", "rules": "고치지 말고 검토만 한다. Run {{run}}"}),
    )
    .await
    .unwrap();
    let role = v["roles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "reviewer")
        .unwrap();
    assert_eq!(
        (
            role["title"].as_str(),
            role["builtin"].as_bool(),
            role["effort"].as_str()
        ),
        (Some("리뷰어"), Some(false), Some("max"))
    );
    assert_eq!(
        ctx.skills.get().section("roles/role-reviewer", "rules"),
        Some("고치지 말고 검토만 한다. Run {{run}}")
    );
    assert!(ctx.config().role_known("reviewer"));
    assert!(
        save_role(&r, json!({"name": "reviewer", "rules": "{{secret}}"}))
            .await
            .is_err()
    );
    // 기본 역할은 모델 · 강도만
    save_role(&r, json!({"name": "developer", "effort": "low"}))
        .await
        .unwrap();
    assert_eq!(ctx.config().roles["developer"].effort, "low");
    assert!(delete_role(&r, "developer").await.is_err());
    delete_role(&r, "reviewer").await.unwrap();
    assert!(!ctx.config().role_known("reviewer"));
    assert!(
        ctx.skills
            .get()
            .section("roles/role-reviewer", "rules")
            .is_none()
    );
}

#[tokio::test]
async fn a_system_model_keeps_its_effort() {
    let t = TestCtx::new("{}");
    let ctx = t.ctx.clone();
    let r = tting_task_manager_chat::rpc(ctx.clone());
    let set = async |a: Value| r.call("agents.set_system_model", a).await;
    // 대화 · Run 의 노력은 영역 설정에, 판정 · 일괄의 노력은 모델 값에
    set(json!({"role": "run", "model": "claude-sonnet-5-5", "effort": "low"}))
        .await
        .unwrap();
    set(json!({"role": "judge", "model": "claude-sonnet-5-5", "effort": "max"}))
        .await
        .unwrap();
    let cfg = ctx.config();
    assert_eq!(cfg.models.run_model(), "claude-sonnet-5-5");
    assert_eq!(cfg.work.run.effort, "low");
    assert_eq!(cfg.models.judge, "claude-sonnet-5-5-max");
    let v = r.call("agents.overview", json!({})).await.unwrap();
    assert_eq!(
        v["areas"]["run"],
        json!({"model": "claude-sonnet-5-5", "effort": "low"})
    );
    assert_eq!(v["system_models"]["judge"], "claude-sonnet-5-5-max");
    // 노력을 말하지 않으면 두고, 모델 값에 붙어 있으면 그것으로, 비우면 지운다
    for (a, effort) in [
        (json!({"role": "run", "model": "claude-opus-5-5"}), "low"),
        (
            json!({"role": "run", "model": "claude-opus-5-5-high"}),
            "high",
        ),
        (
            json!({"role": "run", "model": "claude-opus-5-5", "effort": ""}),
            "",
        ),
    ] {
        set(a).await.unwrap();
        assert_eq!(ctx.config().work.run.effort, effort);
        assert_eq!(ctx.config().models.run_model(), "claude-opus-5-5");
    }
    assert!(
        set(json!({"role": "batch", "model": "claude-haiku-5-5", "effort": "ultra"}))
            .await
            .is_err()
    );
}
