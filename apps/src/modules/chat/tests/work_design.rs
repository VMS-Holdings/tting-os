//! 작업 설계 설정: 영역 · 역할을 config.yml 과 스킬 사본에 쓰고 다시 읽는다 (DB 없음).

use tting_os_chat::design::{self, AreaArgs, RoleArgs};
use tting_os_config::{Config, Paths};
use tting_os_runtime::Ctx;
use tting_os_testkit::repo_root;

fn ctx() -> (std::sync::Arc<Ctx>, tempfile::TempDir) {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path().join("home"), repo_root());
    (
        Ctx::for_test(paths, Config::default(), None, None, None),
        tmp,
    )
}

fn role(name: &str) -> RoleArgs {
    RoleArgs {
        name: name.into(),
        title: None,
        model: None,
        effort: None,
        rules: None,
    }
}

#[test]
fn areas_and_roles_round_trip() {
    let (ctx, _tmp) = ctx();
    let v = design::set_area(
        &ctx,
        AreaArgs {
            area: "task_chat".into(),
            model: Some("claude-haiku-5-5".into()),
            effort: Some("high".into()),
            ask: Some(vec!["Bash".into(), "Edit".into()]),
            deny: Some(vec!["Bash".into(), "WebFetch".into()]),
        },
    )
    .unwrap();
    let a = &v["areas"]["task_chat"];
    assert_eq!(a["model"], "claude-haiku-5-5");
    assert_eq!(a["follows"], false);
    assert_eq!(a["effort"], "high");
    // 막은 도구는 승인 목록에서 빠진다
    assert_eq!(a["ask"], serde_json::json!(["Edit"]));
    assert_eq!(a["deny"], serde_json::json!(["Bash", "WebFetch"]));
    assert_eq!(ctx.config().work.task_chat.deny, vec!["Bash", "WebFetch"]);
    // 비우면 일반 대화 모델을 따른다
    let v = design::set_area(
        &ctx,
        AreaArgs {
            area: "task_chat".into(),
            model: Some(String::new()),
            effort: Some(String::new()),
            ask: None,
            deny: None,
        },
    )
    .unwrap();
    assert_eq!(v["areas"]["task_chat"]["follows"], true);
    assert_eq!(
        v["areas"]["task_chat"]["model"],
        v["areas"]["chat"]["model"]
    );
    assert!(
        design::set_area(
            &ctx,
            AreaArgs {
                area: "chat".into(),
                model: Some(String::new()),
                effort: None,
                ask: None,
                deny: None,
            },
        )
        .is_err(),
        "일반 대화 모델은 비울 수 없다"
    );

    // 내 역할: 지침은 스킬 사본, 나머지는 config.yml
    assert!(
        design::save_role(&ctx, role("reviewer")).is_err(),
        "새 역할은 지침이 필요"
    );
    let v = design::save_role(
        &ctx,
        RoleArgs {
            title: Some("리뷰어".into()),
            effort: Some("max".into()),
            rules: Some("고치지 말고 검토만 한다. Run {{run}}".into()),
            ..role("reviewer")
        },
    )
    .unwrap();
    let r = v["roles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "reviewer")
        .unwrap();
    assert_eq!(
        (
            r["title"].as_str(),
            r["builtin"].as_bool(),
            r["effort"].as_str()
        ),
        (Some("리뷰어"), Some(false), Some("max"))
    );
    assert_eq!(
        ctx.skills.get().section("roles/role-reviewer", "rules"),
        Some("고치지 말고 검토만 한다. Run {{run}}")
    );
    assert!(ctx.config().role_known("reviewer"));
    assert!(
        design::save_role(
            &ctx,
            RoleArgs {
                rules: Some("{{secret}}".into()),
                ..role("reviewer")
            }
        )
        .is_err()
    );
    // 기본 역할은 모델 · 강도만
    design::save_role(
        &ctx,
        RoleArgs {
            effort: Some("low".into()),
            ..role("developer")
        },
    )
    .unwrap();
    assert_eq!(ctx.config().roles["developer"].effort, "low");
    assert!(design::delete_role(&ctx, "developer").is_err());
    design::delete_role(&ctx, "reviewer").unwrap();
    assert!(!ctx.config().role_known("reviewer"));
    assert!(
        ctx.skills
            .get()
            .section("roles/role-reviewer", "rules")
            .is_none()
    );
}
