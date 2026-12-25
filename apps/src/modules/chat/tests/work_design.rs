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
    save_role(&r, json!({"name": "developer", "effort": "low"}))
        .await
        .unwrap();
    assert_eq!(ctx.config().roles["developer"].effort, "low");
    assert!(delete_role(&r, "developer").await.is_err());
    assert!(
        r.call("agents.reset_role", json!({"name": "reviewer"}))
            .await
            .is_err()
    );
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
async fn role_skills_are_switched_added_and_reset() {
    let t = TestCtx::new("{}");
    let ctx = t.ctx.clone();
    let r = tting_task_manager_chat::rpc(ctx.clone());
    let dev = |v: &Value| {
        let mut roles = v["roles"].as_array().unwrap().iter();
        roles.find(|r| r["name"] == "developer").unwrap().clone()
    };
    let skill = |role: &Value, name: &str| {
        let mut all = role["skills"].as_array().unwrap().iter();
        all.find(|s| s["name"] == name).cloned()
    };
    let first = dev(&r.call("agents.work", json!({})).await.unwrap());
    assert_eq!(
        (&first["enabled"], &first["changed"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(skill(&first, "paradev").unwrap()["on"], false);

    let set = json!({"paradev": true, "qa-report": false, "writing": true, "pr-workflow": true});
    let v = save_role(
        &r,
        json!({"name": "developer", "enabled": false, "skills": set}),
    )
    .await
    .unwrap();
    let role = dev(&v);
    assert_eq!(
        (&role["enabled"], &role["changed"]),
        (&json!(false), &json!(true))
    );
    assert_eq!(
        skill(&role, "writing").unwrap(),
        json!({"name": "writing", "on": true, "default": false})
    );
    let kept = &ctx.config().roles["developer"].skills;
    assert!(
        !kept.contains_key("pr-workflow"),
        "기본값과 같은 것은 적지 않는다"
    );
    assert_eq!(kept.len(), 3);

    let v = save_role(
        &r,
        json!({"name": "developer", "skills": {"writing": null, "paradev": false}}),
    )
    .await
    .unwrap();
    assert!(skill(&dev(&v), "writing").is_none());
    assert_eq!(ctx.config().roles["developer"].skills.len(), 1);
    let gone = json!({"name": "developer", "skills": {"no-such": true}});
    assert!(save_role(&r, gone).await.is_err());

    let v = r
        .call("agents.reset_role", json!({"name": "developer"}))
        .await
        .unwrap();
    assert_eq!(dev(&v), first);
    assert!(!ctx.config().roles.contains_key("developer"));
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

/// 사람이 볼 HTML 의 규칙은 영역마다 지침 목록에 있고, 일반 대화 · 할 일 대화의 규칙 끝에 스킬 폴더를 채워 붙는다.
#[tokio::test]
async fn every_area_carries_the_page_rules() {
    use tting_task_manager_chat::{NewSession, store};
    use tting_task_manager_skills::PAGES;

    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let v = tting_task_manager_chat::rpc(ctx.clone())
        .call("agents.work", json!({}))
        .await
        .unwrap();
    for area in ["chat", "task_chat", "run"] {
        let skills = v["areas"][area]["skills"].as_array().unwrap();
        assert!(skills.iter().any(|s| s == PAGES), "{area}: {skills:?}");
    }

    let db = ctx.app_sqlite().unwrap().clone();
    db.write(|tx| {
        tting_task_manager_db::exec(
            tx,
            "INSERT INTO items (id, kind, title, status, source, source_id, workspace, created_at)
             VALUES ('T1', 'task', 'T1', 'todo', 'manual', 'T1', 'main', 0)",
            [],
        )
    })
    .await
    .unwrap();
    let eng = tting_task_manager_chat::engine(&ctx);
    let dir = ctx.skills.get().dir(PAGES).unwrap().to_path_buf();
    assert!(dir.join("references/page.html").is_file());
    for task_id in [None, Some("T1".to_string())] {
        let new = NewSession {
            kind: "app".into(),
            task_id: task_id.clone(),
            ..Default::default()
        };
        let s = store::create(&db, new).await.unwrap();
        let rules = eng.app_rules(&s).unwrap();
        let at = rules.find("[Pages and visuals]").expect("page rules");
        assert!(!rules.contains("{{"), "{rules}");
        assert!(rules[at..].contains(&format!("{}/SKILL.md", dir.to_string_lossy())));
        if task_id.is_some() {
            assert!(rules.contains("- `developer`: ") && rules.contains("- `life`: "));
            assert!(rules.find("cockpit").unwrap() < at);
        }
    }
}
