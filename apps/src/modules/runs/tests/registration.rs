//! 실제 `skills/` 로 도구 등록 · 프롬프트 스킬 렌더 확인 (DB 없이).

use std::sync::Arc;

use tting_task_manager_mcp::ToolRegistry;
use tting_task_manager_server_kit::Rpc;
use tting_task_manager_skills::slots;
use tting_task_manager_testkit::TestCtx;

fn ctx() -> TestCtx {
    TestCtx::new("{}")
}

#[test]
fn registers_run_and_work_tools() {
    let t = ctx();
    let c = t.ctx.clone();
    let mut app = ToolRegistry::new("tting-task-manager", &["app-sessions/app-mcp-tools-runs"]);
    tting_task_manager_runs::tools(c.clone(), &mut app).unwrap();
    let mut names = app.names();
    names.sort();
    assert_eq!(
        names,
        [
            "comments_answer",
            "list_runs",
            "preview_add",
            "run_done",
            "run_draft",
            "run_plan",
            "run_pr",
            "run_request",
            "run_ticket",
            "run_workspace",
            "slack_handoff"
        ]
    );
    let mut work = ToolRegistry::new("tting-task-manager-work", &["app-sessions/work-mcp-tools"]);
    tting_task_manager_runs::work_tools(c.clone(), Arc::new(Rpc::new()), &mut work).unwrap();
    assert_eq!(work.names().len(), 9);
    assert!(work.names().iter().all(|n| n.starts_with("work_")));
    // `/mcp` 에도 같이 노출할 수 있어야 한다 (이름 충돌 없음)
    app.extend_from(&work).unwrap();
    // 스키마에 설명이 들어갔다
    let t = app.find("run_draft").unwrap();
    assert!(
        t.input_schema["properties"]["questions"]["description"]
            .as_str()
            .unwrap()
            .contains("40 characters")
    );
}

#[test]
fn prompt_skills_render() {
    let t = ctx();
    let c = &t.ctx;
    let s = c.skills.get();
    let run = slots! {"run" => "R1"};
    for id in [
        "delegated-runs/run-keep-going-nudge",
        "delegated-runs/run-resume-after-restart",
        "delegated-runs/run-restart-message",
        "delegated-runs/run-session-restart-message",
        "delegated-runs/run-next-step-ticket-first",
    ] {
        assert!(
            s.render(id, "message", &run).unwrap().contains("R1"),
            "{id}"
        );
    }
    assert!(
        !s.render(
            "delegated-runs/run-resume-after-account-switch",
            "message",
            &slots! {}
        )
        .unwrap()
        .is_empty()
    );
    assert!(
        s.render(
            "delegated-runs/session-carry-over",
            "message",
            &slots! {"transcript" => "T"}
        )
        .unwrap()
        .contains("T")
    );
    assert!(
        s.render(
            "delegated-runs/run-handoff-message",
            "message",
            &slots! {"model" => "agy:x"}
        )
        .unwrap()
        .contains("agy:x")
    );
    assert!(
        s.render(
            "delegated-runs/preview-comments-message",
            "message",
            &slots! {"comments" => "- c1: x", "said" => None::<String>}
        )
        .unwrap()
        .contains("c1")
    );
    let chat = s
        .render(
            "app-sessions/preview-comments-message",
            "message",
            &slots! {"comments" => "/a/b.md\n- c2: y", "said" => "고쳐 줘"},
        )
        .unwrap();
    assert!(
        chat.starts_with("고쳐 줘") && chat.contains("comments_answer") && chat.contains("- c2: y")
    );
    // 시작 메시지: 빈 슬롯 줄은 빠진다
    let start = s
        .render(
            "delegated-runs/run-start-message",
            "message",
            &slots! {"run" => "R1", "ref" => "#T", "title" => "제목", "source_ref" => None::<String>, "url" => None::<String>,
                     "from" => None::<String>, "where" => None::<String>, "cwd" => "/w/files", "branch" => None::<String>,
                     "detail" => None::<String>, "note" => "명세",
                     "rules" => None::<String>, "related" => None::<String>, "past" => None::<String>, "text" => None::<String>,
                     "files" => "\n- /d/files/F1/a.png (image/png, 2 KB)"},
        )
        .unwrap();
    assert!(start.contains("명세") && !start.contains("Link:"));
    assert!(
        start.contains("these paths: \n- /d/files/F1/a.png"),
        "할 일의 첨부: {start}"
    );
    assert!(start.contains("Working folder: /w/files") && !start.contains("Branch:"));
    assert!(
        s.render(
            "app-sessions/task-chat-room-rules",
            "rules",
            &slots! {"ref" => "#T", "roles" => "- `developer`: code"}
        )
        .unwrap()
        .contains("- `developer`: code")
    );
    assert!(
        s.render(
            "app-sessions/task-chat-room-rules",
            "merged-summary",
            &slots! {"title" => "a", "summary" => "b"}
        )
        .is_ok()
    );
    assert!(
        s.render(
            "app-sessions/task-chat-room-rules",
            "merge-summary-system",
            &slots! {"title" => "a"}
        )
        .is_ok()
    );
    assert!(
        s.section("app-sessions/task-chat-room-rules", "gather-request")
            .is_some()
    );
    assert!(
        s.render(
            "app-sessions/app-mcp-instructions",
            "rules",
            &slots! {"today" => "2026-12-12", "me" => "me", "language" => "ko"}
        )
        .unwrap()
        .contains("2026-12-12")
    );
    drop(s);
    for role in tting_task_manager_config::BUILTIN_ROLES {
        let r = run_as(role);
        let rules = tting_task_manager_runs::service::run_rules(c, &r).unwrap();
        assert!(rules.contains("Run `R1`"));
        assert!(!rules.contains("{{"), "{role}");
        let pages = rules.find("[Pages and visuals]").expect("page rules");
        let role_at = rules.find(&format!("[Role: {role}]")).unwrap();
        assert!(pages < role_at, "역할의 규칙이 뒤에 온다: {role}");
        assert!(
            rules
                .replace('\\', "/")
                .contains("app-sessions/visualization-html/references/page.html")
        );
        let list = rules.find("[Skills of this role]").expect("skill list");
        assert!(role_at < list, "{role}");
        assert!(rules[list..].contains("/SKILL.md`") || rules[list..].contains("\\SKILL.md`"));
    }
}

fn run_as(role: &str) -> tting_task_manager_runs::Run {
    tting_task_manager_runs::Run {
        id: "R1".into(),
        task_id: "T".into(),
        session_id: None,
        state: "working".into(),
        origin: "app".into(),
        start_after: None,
        schedule_id: None,
        waiting_for: None,
        prev_status: None,
        note: None,
        name: None,
        model: None,
        role: Some(role.into()),
        kind: None,
        estimate_minutes: None,
        plan: None,
        project: None,
        branch: None,
        worktree: None,
        ticket_ref: None,
        ticket_url: None,
        pr_url: None,
        draft_title: None,
        draft_body: None,
        preview: None,
        summary: None,
        questions: serde_json::json!([]),
        nudges: 0,
        resumes: 0,
        pending_result: false,
        merged_from: None,
        last_error: None,
        started_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        finished_at: None,
        seen_at: None,
        before_reply: None,
        prs: vec![],
    }
}

/// 켠 스킬만 목록에 들고, 지난 이름의 Run 은 이어받은 역할로 돈다. 지운 역할의 Run 은 역할 지침 없이 돈다.
#[test]
fn a_run_reads_the_skills_turned_on_for_its_role() {
    let t = TestCtx::new(
        "roles:\n  developer: { skills: { paradev: true, qa-report: false, writing: true } }\n  hr: { skills: { work-records: false } }\n",
    );
    let rules = |role: &str| {
        let text = tting_task_manager_runs::service::run_rules(&t.ctx, &run_as(role)).unwrap();
        text.replace('\\', "/")
    };
    let dev = rules("developer");
    for on in ["paradev", "writing", "pr-workflow"] {
        assert!(dev.contains(&format!("role-skills/{on}/SKILL.md`")), "{on}");
    }
    assert!(!dev.contains("role-skills/qa-report/"));
    assert!(!rules("hr").contains("[Skills of this role]"));
    assert!(
        rules("pm").contains("[Role: planner]") && rules("design").contains("[Role: designer]")
    );
    assert!(!rules("gone").contains("[Role:"));
}

#[test]
fn tools_name_every_role() {
    let t = ctx();
    let s = t.ctx.skills.get();
    for (id, key) in [
        ("app-mcp-tools-runs", "run_request.args.role"),
        ("work-mcp-tools", "work_run_control.args.role"),
        ("connect-mcp-tools", "start_run.args.role"),
        ("shared-mcp-tools", "edit_automation.args.role"),
    ] {
        let text = s.section(&format!("app-sessions/{id}"), key).unwrap();
        for role in tting_task_manager_config::BUILTIN_ROLES {
            assert!(text.contains(&format!("`{role}`")), "{id}: {role}");
        }
    }
}
