//! 화면 RPC 와 MCP 도구가 같이 가는지, 새 자료 도구가 실제로 도는지 본다.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_mcp::ToolRegistry;
use tting_task_manager_server_kit::Rpc;
use tting_task_manager_testkit::TestCtx;

/// 도구가 이보다 많은 서버를 받지 않는 클라이언트가 있다 (Antigravity).
const TOOLS_MAX: usize = 100;

/// 바깥 에이전트용 도구 → 그 도구가 하는 화면 RPC.
const COVERED: &[(&str, &[&str])] = &[
    ("list_accounts", &["accounts.list", "mail.accounts"]),
    ("list_tasks", &["app.tasks", "app.memos"]),
    ("get_task", &["app.item", "app.made_from"]),
    (
        "get_today",
        &["app.today", "app.agenda", "app.my_turn", "app.live"],
    ),
    ("create_task", &["app.capture"]),
    ("update_task", &["app.update"]),
    ("move_task", &["app.move"]),
    ("decide_task", &["app.decide"]),
    ("report_task", &["app.report", "app.finish"]),
    ("search_all", &["app.search", "app.find"]),
    (
        "manage_task",
        &[
            "app.delete",
            "app.merge",
            "app.undo",
            "app.to_task",
            "runs.delete",
            "runs.undelete",
        ],
    ),
    ("list_folders", &["folders.tree"]),
    (
        "edit_folder",
        &[
            "folders.archive",
            "folders.create",
            "folders.delete",
            "folders.kind_create",
            "folders.move",
            "folders.place",
            "folders.restore_task",
            "folders.update",
        ],
    ),
    (
        "list_people",
        &["app.people", "app.connections", "memory.connections"],
    ),
    ("edit_person", &["app.person_group", "app.person_id"]),
    ("get_work_summary", &["app.notes", "app.scrum"]),
    ("save_scrum", &["app.scrum_save"]),
    ("list_activities", &["app.timeline", "memory.events"]),
    (
        "list_chats",
        &["chat.rooms", "chat.processes", "chat.topics"],
    ),
    (
        "get_chat",
        &["chat.room", "chat.messages", "chat.trace", "work.trace"],
    ),
    ("create_chat", &["chat.create"]),
    ("send_chat_message", &["chat.send", "assistant.send"]),
    ("stop_chat", &["chat.stop"]),
    ("answer_approval", &["chat.approve"]),
    (
        "edit_chat",
        &[
            "chat.delete",
            "chat.delete_topic",
            "chat.leave_interrupted",
            "chat.resume",
            "chat.save_topic",
            "chat.set_done",
            "chat.set_model",
            "chat.set_topic",
        ],
    ),
    (
        "list_task_files",
        &[
            "chat.file",
            "chat.file_data",
            "chat.file_path",
            "chat.files",
            "files.list",
            "files.path",
            "files.image",
            "preview.comments",
            "preview.file",
            "preview.get",
            "preview.html",
            "preview.list",
            "preview.path",
        ],
    ),
    ("edit_file", &["files.attach", "files.put", "files.remove"]),
    (
        "edit_preview_comment",
        &[
            "preview.add",
            "preview.edit",
            "preview.remove",
            "preview.send",
        ],
    ),
    (
        "list_runs",
        &["runs.list", "runs.live", "work.overview", "work.task_board"],
    ),
    ("get_run", &["runs.get", "runs.place", "work.inspect"]),
    ("start_run", &["runs.start", "runs.start_many"]),
    ("reply_run", &["runs.reply"]),
    ("stop_run", &["runs.stop"]),
    ("restart_run", &["runs.restart", "runs.restart_session"]),
    ("accept_run", &["runs.accept"]),
    ("discard_run", &["runs.discard"]),
    (
        "list_automations",
        &["schedules.list", "jobs.list", "jobs.history", "watch.list"],
    ),
    (
        "edit_automation",
        &[
            "schedules.save",
            "schedules.delete",
            "jobs.save",
            "jobs.delete",
            "jobs.run_now",
        ],
    ),
    ("edit_watch", &["watch.add", "watch.set", "watch.check_now"]),
    (
        "search_knowledge",
        &["knowledge.search", "knowledge.communities"],
    ),
    ("get_knowledge", &["knowledge.node", "knowledge.graph"]),
    ("list_pending_knowledge", &["knowledge.pending"]),
    ("review_knowledge", &["knowledge.review"]),
    ("resolve_conflict", &["knowledge.resolve"]),
    (
        "check_duplicate_work",
        &["knowledge.check_duplicate", "knowledge.judge_duplicate"],
    ),
    ("memory_health", &["knowledge.health"]),
    ("list_vaults", &["vault.list", "vault.check"]),
    (
        "edit_vault",
        &["vault.save", "vault.set_default", "vault.delete"],
    ),
    ("list_notes", &["note.tree", "note.trash"]),
    ("get_note", &["note.get", "note.image", "note.activity"]),
    (
        "edit_note",
        &[
            "note.add_image",
            "note.create",
            "note.delete",
            "note.empty_trash",
            "note.move",
            "note.purge",
            "note.restore",
            "note.save",
        ],
    ),
    (
        "list_mail",
        &[
            "mail.list",
            "mail.read",
            "mail.received",
            "memory.mail",
            "memory.mails",
        ],
    ),
    (
        "edit_output",
        &[
            "mail.save",
            "mail.attach",
            "mail.detach",
            "mail.discard",
            "outputs.cancel",
        ],
    ),
    ("list_outputs", &["outputs.list"]),
    ("list_calendars", &["calendar.list"]),
    ("list_calendar_events", &["calendar.events"]),
    ("create_calendar_event", &["calendar.create_event"]),
    ("update_calendar_event", &["calendar.update_event"]),
    ("delete_calendar_event", &["calendar.delete_event"]),
    ("list_task_intake", &["task_mcp.list", "task_mcp.received"]),
    ("decide_task_intake", &["task_mcp.decide", "task_mcp.sync"]),
    (
        "get_collect_status",
        &["memory.status", "memory.collecting"],
    ),
    ("list_subscriptions", &["memory.subscriptions"]),
    ("collect_now", &["memory.collect_now"]),
    ("list_notices", &["notices.list"]),
    ("mark_notices_read", &["notices.read"]),
    ("list_workspaces", &["workspaces.list", "projects.list"]),
    (
        "edit_workspace",
        &[
            "projects.create",
            "projects.delete",
            "projects.rename",
            "projects.sync",
            "workspaces.create",
            "workspaces.delete",
            "workspaces.info",
            "workspaces.rename",
        ],
    ),
    ("search_market", &["market.search", "market.home"]),
    ("get_market_item", &["market.detail", "market.runs"]),
    ("run_market_item", &["market.run"]),
    ("export_data", &["data.export", "data.info"]),
    ("import_data", &["data.import"]),
    ("prepare_data_folder", &["data.prepare"]),
    ("back_up_data", &["doctor.backup"]),
    ("get_usage", &["skillhub.usage"]),
    ("list_usage", &["skillhub.events"]),
];

/// MCP 로 내지 않는 RPC 와 그 까닭. 끝이 `.*` 면 그 묶음 전부.
const LEFT_OUT: &[(&str, &[&str])] = &[
    (
        "설정 · 로그인은 사람이 화면에서 한다",
        &[
            "accounts.add_custom_mcp",
            "accounts.catalog",
            "accounts.connect",
            "accounts.login_cancel",
            "accounts.login_url",
            "accounts.remove",
            "accounts.rename",
            "accounts.set_write",
            "agents.*",
            "assistant.get",
            "assistant.make_character",
            "assistant.media_read",
            "assistant.source_delete",
            "assistant.source_put",
            "kakaotalk.*",
            "local_app.*",
            "remote.*",
            "settings.*",
            "skills.*",
            "task_mcp.set",
            "tting.*",
        ],
    ),
    (
        "플러그인은 자기 MCP 를 따로 낸다. 넣고 빼는 일은 사람이 화면에서 한다",
        &["plugins.*"],
    ),
    (
        "CLI 의 스킬 · MCP 관리와 시험은 화면에서만 한다",
        &[
            "eval.*",
            "lab.*",
            "skillhub.delete",
            "skillhub.install",
            "skillhub.mcp",
            "skillhub.mcp_check",
            "skillhub.mcp_login",
            "skillhub.mcp_login_cancel",
            "skillhub.overview",
            "skillhub.rescan",
            "skillhub.reveal",
            "skillhub.review",
            "skillhub.save",
            "skillhub.setup",
            "skillhub.setup_set",
            "skillhub.skill",
            "skillhub.uninstall",
        ],
    ),
    (
        "보내기는 사람이 내용을 보고 화면에서 누른다",
        &["mail.mark_sent", "outputs.release"],
    ),
    (
        "화면의 상태: 아이콘 자리 · 칸 배치 · 읽음 표시 · 처음 켬 안내",
        &[
            "app.layout",
            "app.set_layout",
            "app.setup",
            "app.setup_close",
            "assistant.screen",
            "chat.seen",
            "chat.set_layout",
            "folders.cell",
            "jobs.seen",
            "runs.seen",
            "usage.*",
        ],
    ),
    (
        "글 속 경로를 링크로 그리는 화면의 일이다. 에이전트는 경로를 바로 읽는다",
        &["chat.find_files"],
    ),
    (
        "사람이 적은 글을 앱이 정리한다. AI 는 `update_task` 로 제목과 본문을 직접 고친다",
        &["app.tidy"],
    ),
    (
        "앱이 주기로 스스로 한다",
        &[
            "doctor.run",
            "kg.rebuild",
            "knowledge.feedback",
            "knowledge.mirror",
            "knowledge.proposals",
            "knowledge.refresh",
            "knowledge.rollup",
            "memory.enrich_now",
        ],
    ),
    (
        "모듈끼리 부른다",
        &[
            "memory.calls",
            "memory.export_page",
            "memory.import",
            "memory.record_sent",
        ],
    ),
    (
        "앱 안 대화의 `work_*` 도구가 한다",
        &[
            "runs.set_model",
            "work.chat_control",
            "work.engine",
            "work.handoff",
            "work.run_control",
        ],
    ),
];

/// Slack · Figma 도구는 따로 낸다. 읽기만 하는 것은 정해진 이름이고(앱 안 작업이 묻지 않고 쓴다), 나머지는 보내기 하나다.
#[tokio::test]
async fn slack_and_figma_tools_are_small_servers() {
    let t = TestCtx::sqlite("{}").await;
    let slack = crate::build_slack_tools(&t.ctx).unwrap();
    let figma = crate::build_figma_tools(&t.ctx).unwrap();
    let of = |reg: &ToolRegistry| -> BTreeSet<String> {
        reg.tools().iter().map(|t| t.name.to_string()).collect()
    };
    let want = |read: &[&str], send: &str| -> BTreeSet<String> {
        read.iter().chain([&send]).map(|t| t.to_string()).collect()
    };
    use tting_task_manager_figma::READ_TOOLS as FIGMA;
    use tting_task_manager_slack::READ_TOOLS as SLACK;
    assert_eq!(of(&slack), want(&SLACK, "send_slack_message"));
    assert_eq!(of(&figma), want(&FIGMA, "send_figma_comment"));
}

struct Servers {
    t: TestCtx,
    rpc: Arc<Rpc>,
    app: ToolRegistry,
    connect: ToolRegistry,
}

impl Servers {
    async fn new(yml: &str) -> Self {
        let t = TestCtx::sqlite(yml).await;
        std::fs::create_dir_all(&t.paths().home).unwrap();
        std::fs::write(t.paths().config_file(), yml).unwrap();
        let rpc = Arc::new(crate::build_rpc(&t.ctx));
        t.ctx.set_rpc(&rpc);
        let (app, _) = crate::build_tools(&t.ctx, &rpc).unwrap();
        let connect = crate::build_connect_tools(&t.ctx, &rpc).unwrap();
        Self {
            t,
            rpc,
            app,
            connect,
        }
    }

    async fn call(&self, tool: &str, args: Value) -> Value {
        self.try_call(tool, args)
            .await
            .unwrap_or_else(|e| panic!("{tool}: {e}"))
    }

    async fn try_call(&self, tool: &str, args: Value) -> Result<Value, String> {
        let out = self.connect.call(tool, args, Default::default()).await;
        out.map(|o| o.result).map_err(|e| e.text().to_string())
    }
}

fn hits(pattern: &str, method: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(head) => method.starts_with(head),
        None => method == pattern,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_screen_rpc_has_a_tool_or_a_reason() {
    let s = Servers::new("{}").await;
    let tools: BTreeSet<&str> = s.connect.names().into_iter().collect();
    let methods = s.rpc.names();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for (tool, list) in COVERED {
        assert!(tools.contains(tool), "no such tool: {tool}");
        for m in *list {
            assert!(methods.contains(m), "no such RPC: {m}");
            *seen.entry(m).or_default() += 1;
        }
    }
    for p in LEFT_OUT.iter().flat_map(|(_, l)| *l) {
        assert!(methods.iter().any(|m| hits(p, m)), "no such RPC: {p}");
    }
    let undecided: Vec<&&str> = methods
        .iter()
        .filter(|m| {
            let left = LEFT_OUT
                .iter()
                .flat_map(|(_, l)| *l)
                .filter(|p| hits(p, m))
                .count();
            seen.get(**m).copied().unwrap_or_default() + left != 1
        })
        .collect();
    assert!(
        undecided.is_empty(),
        "COVERED 나 LEFT_OUT 가운데 한 곳에 적는다: {undecided:?}"
    );
    for m in tting_task_manager_chat::CALL_READS {
        assert!(methods.contains(&m), "no such RPC: {m}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn both_servers_stay_under_the_tool_limit() {
    let s = Servers::new("{}").await;
    for (name, reg) in [("/mcp", &s.app), ("/mcp/connect", &s.connect)] {
        let n = reg.tools().len();
        assert!(n <= TOOLS_MAX, "{name} has {n} tools");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn note_pages_are_written_moved_and_restored() {
    let s = Servers::new("{}").await;
    let edit = |a: Value| s.call("edit_note", a);
    let top = edit(json!({"action": "create", "title": "Ops"})).await["path"].clone();
    let page = edit(json!({"action": "create", "title": "Cert", "parent": top, "body": "old"}))
        .await["path"]
        .clone();
    let read = s.call("get_note", json!({"path": page})).await;
    assert_eq!(read["body"], "old");
    edit(json!({"action": "save", "path": page, "body": "new", "revision": read["revision"]}))
        .await;
    let stale = json!({"action": "save", "path": page, "body": "x", "revision": read["revision"]});
    assert!(s.try_call("edit_note", stale).await.is_err());

    let png = s.t.paths().home.join("a.png");
    std::fs::write(&png, [0x89, b'P', b'N', b'G']).unwrap();
    let src = edit(json!({"action": "add_image", "path": page, "file": png})).await;
    assert!(src["src"].is_string(), "{src}");

    edit(json!({"action": "delete", "path": page})).await;
    let trash = s.call("list_notes", json!({"trash": true})).await;
    let id = trash["items"][0]["id"].clone();
    edit(json!({"action": "restore", "id": id})).await;
    let back = s.call("get_note", json!({"path": page})).await;
    assert_eq!(back["body"], "new");
    let who = s.rpc.call("note.activity", json!({"path": page})).await;
    let who = who.unwrap()["items"][0]["actor"].clone();
    assert_eq!(who, "agent", "AI 가 한 일로 남는다");
}

#[tokio::test(flavor = "multi_thread")]
async fn tasks_are_filed_merged_and_deleted() {
    let s = Servers::new("workspaces:\n  - {name: acme, projects: [{name: web}]}\n").await;
    let make = |title: &'static str| s.call("create_task", json!({"title": title}));
    let (a, b) = (
        make("A").await["ref"].clone(),
        make("B").await["ref"].clone(),
    );

    let folder = json!({"action": "create", "name": "Release"});
    let folder = s.call("edit_folder", folder).await["id"].clone();
    let place = json!({"action": "place_task", "ref": a, "folder_id": folder});
    s.call("edit_folder", place).await;
    let tree = s.call("list_folders", json!({})).await;
    assert_eq!(tree["links"][0]["folder_id"], folder);
    assert!(tree.get("cells").is_none());

    s.call("update_task", json!({"ref": a, "project": "web"}))
        .await;
    let found = s.call("list_tasks", json!({"project": "web"})).await;
    assert_eq!(found["items"][0]["project"], "acme/web");

    let merge = json!({"action": "merge", "ref": a, "merge": [b]});
    s.call("manage_task", merge).await;
    let memo = json!({"title": "Call Kim", "kind": "note"});
    let memo = s.call("create_task", memo).await["ref"].clone();
    let from = json!({"action": "from_source", "source": "memo", "key": memo});
    s.call("manage_task", from).await;
    let titles = |v: &Value| -> BTreeSet<String> {
        let items = v["items"].as_array().unwrap().iter();
        items
            .map(|t| t["title"].as_str().unwrap().to_string())
            .collect()
    };
    let all = s.call("list_tasks", json!({})).await;
    assert_eq!(titles(&all), ["A", "Call Kim"].map(String::from).into());
    let memos = s.call("list_tasks", json!({"kind": "note"})).await;
    assert_eq!(titles(&memos).len(), 0, "메모가 할 일이 된다");

    let run = json!({"task": a, "note": "Look at the logs"});
    let run = s.call("start_run", run).await["id"].clone();
    let runs = || s.call("list_runs", json!({"task": a}));
    s.call("manage_task", json!({"action": "delete_run", "run": run}))
        .await;
    assert_eq!(runs().await["items"], json!([]));
    s.call("manage_task", json!({"action": "undelete_run", "run": run}))
        .await;
    assert_eq!(runs().await["items"][0]["state"], "stopped");
    s.call("manage_task", json!({"action": "delete", "ref": a}))
        .await;
    s.call("manage_task", json!({"action": "undo", "ref": a}))
        .await;
    assert_eq!(runs().await["items"][0]["id"], run);
    s.call("manage_task", json!({"action": "delete", "ref": a}))
        .await;
    let all = s.call("list_tasks", json!({})).await;
    assert_eq!(titles(&all), ["Call Kim"].map(String::from).into());
}

#[tokio::test(flavor = "multi_thread")]
async fn files_and_automations_are_kept_and_changed() {
    let s = Servers::new("{}").await;
    let task = s.call("create_task", json!({"title": "A"})).await["ref"].clone();
    let file = s.t.paths().home.join("notes.txt");
    std::fs::write(&file, "hello").unwrap();
    let attach = json!({"action": "attach", "task": task, "path": file});
    s.call("edit_file", attach).await;
    let files = s.call("list_task_files", json!({"task": task})).await["files"].clone();
    let kept = files[0]["path"].as_str().unwrap();
    assert_eq!(std::fs::read_to_string(kept).unwrap(), "hello");
    let remove = json!({"action": "remove", "id": files[0]["id"]});
    s.call("edit_file", remove).await;
    let files = s.call("list_task_files", json!({"task": task})).await["files"].clone();
    assert_eq!(files, json!([]));

    let recur = json!({"kind": "cron", "expr": "30 9 * * 1-5"});
    for kind in ["run", "prompt"] {
        let new = json!({"action": "save", "kind": kind, "title": "Morning", "text": "Look at the mail", "recur": recur});
        s.call("edit_automation", new).await;
        let list = s.call("list_automations", json!({})).await;
        let id = list[kind][0]["id"].clone();
        let off = json!({"action": "save", "kind": kind, "id": id, "enabled": false});
        s.call("edit_automation", off).await;
        let now = s.call("list_automations", json!({})).await[kind][0].clone();
        assert_eq!(now["enabled"], false);
        assert_eq!(now["title"], "Morning", "주지 않은 칸은 그대로다");
        assert_eq!(now["recur"], recur);
        s.call(
            "edit_automation",
            json!({"action": "delete", "kind": kind, "id": id}),
        )
        .await;
    }
    let list = s.call("list_automations", json!({})).await;
    assert_eq!(list, json!({"run": [], "prompt": [], "watches": []}));
}

/// 읽기 도구는 빈 앱에서도 답한다.
#[tokio::test(flavor = "multi_thread")]
async fn reading_tools_answer_on_an_empty_app() {
    let s = Servers::new("people: [{handle: jin, name: Jin, me: true}]\n").await;
    for (tool, args) in [
        ("list_notes", json!({})),
        ("list_folders", json!({})),
        ("list_mail", json!({})),
        ("list_mail", json!({"box": "written"})),
        ("list_automations", json!({})),
        ("list_task_intake", json!({})),
        ("list_notices", json!({})),
        ("list_vaults", json!({"check": true})),
        ("list_pending_knowledge", json!({})),
        ("list_people", json!({})),
        ("list_calendars", json!({})),
        ("list_outputs", json!({})),
        ("get_work_summary", json!({"period": "weekly"})),
        ("get_work_summary", json!({"period": "morning"})),
        ("get_collect_status", json!({})),
    ] {
        s.call(tool, args).await;
    }
    let ws = s.call("list_workspaces", json!({})).await;
    assert_eq!(ws["items"], json!([{"name": "default", "projects": []}]));
    s.call(
        "edit_person",
        json!({"action": "set_group", "handle": "jin", "group": "Home"}),
    )
    .await;
    assert_eq!(s.t.ctx.config().people[0].group.as_deref(), Some("Home"));
    s.call("save_scrum", json!({"kind": "morning", "text": "Hi"}))
        .await;
    let post = s
        .call("get_work_summary", json!({"period": "morning"}))
        .await;
    assert_eq!(post["text"], "Hi");
}

/// 에이전트가 받는 「확인할 지식」에는 사람이 고를 충돌만 있다. 저절로 저장될 후보는 화면이 쓰는 RPC 에만 있다.
#[tokio::test(flavor = "multi_thread")]
async fn pending_knowledge_tool_returns_only_conflicts() {
    let s = Servers::new(
        "people: [{handle: alex, name: Alex, me: true}]\nvaults:\n  work: {default: true}\n",
    )
    .await;
    s.call(
        "remember",
        json!({"text": "운영 배포는 화요일 오전에만 한다", "kind": "rule"}),
    )
    .await;
    let screen = s.rpc.call("knowledge.pending", json!({})).await.unwrap();
    assert_eq!(
        screen["candidates"].as_array().unwrap().len(),
        1,
        "{screen}"
    );
    let out = s
        .connect
        .call("list_pending_knowledge", json!({}), Default::default())
        .await
        .unwrap();
    assert_eq!(out.result, json!({"conflicts": []}));
    assert_eq!(out.summary, "0 conflicts to pick");
}
