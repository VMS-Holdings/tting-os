//! 묶음 왕복 · 남의 레코드 · 겹침 처리. memory 쪽은 앱 서버처럼 같은 맥락의 RPC 로 단다.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_mcp::ToolRegistry;
use tting_task_manager_server_kit::Rpc;
use tting_task_manager_testkit::TestCtx;

struct Home {
    t: TestCtx,
    reg: ToolRegistry,
    index: Arc<tting_task_manager_index::IndexJob>,
    _memory: Arc<Rpc>,
}

impl Home {
    async fn new() -> Self {
        let yml = "ports: {app: 9}\n";
        let t = TestCtx::sqlite(yml).await;
        // 가져오면 설정을 파일에서 다시 읽는다
        std::fs::create_dir_all(&t.paths().home).unwrap();
        std::fs::write(t.paths().config_file(), yml).unwrap();
        let memory = Arc::new(tting_task_manager_store::memory_rpc(t.ctx.clone()));
        t.ctx.set_rpc(&memory);
        let index = tting_task_manager_index::open(&t.ctx, None).await.unwrap();
        index.rebuild().await.unwrap();
        let mut reg = ToolRegistry::new("t", &["app-sessions/data-mcp-tools"]);
        tting_task_manager_exchange::tools(t.ctx.clone(), &mut reg).unwrap();
        Self {
            t,
            reg,
            index,
            _memory: memory,
        }
    }

    async fn call(&self, tool: &str, args: Value) -> Value {
        self.try_call(tool, args).await.unwrap()
    }

    async fn try_call(&self, tool: &str, args: Value) -> Result<Value, String> {
        self.reg
            .call(tool, args, Default::default())
            .await
            .map(|o| o.result)
            .map_err(|e| e.to_string())
    }

    async fn put(&self, records: Value) -> Value {
        self.call("import_data", json!({"records": records})).await
    }

    /// 쪽을 끝까지 넘기며 모두 읽는다.
    async fn all(&self, sections: &[&str]) -> Vec<Value> {
        let mut out = Vec::new();
        let mut cursor = Value::Null;
        loop {
            let mut a = json!({"to": "inline", "sections": sections});
            if cursor.is_string() {
                a["cursor"] = cursor;
            }
            let p = self.call("export_data", a).await;
            out.extend(p["records"].as_array().unwrap().clone());
            cursor = p["next_cursor"].clone();
            if cursor.is_null() {
                return out;
            }
        }
    }

    async fn lay_out(&self, topic: &Value, task: &Value, room: &Value) {
        let (topic, room) = (topic.to_string(), room.to_string());
        let task = task.as_str().unwrap().to_owned();
        let db = self.t.ctx.app_sqlite().unwrap();
        db.write(move |tx| {
            tting_task_manager_db::exec(tx, "UPDATE chat_topics SET layout = ?1", [topic])?;
            tting_task_manager_db::exec(
                tx,
                "INSERT INTO task_layouts (task_id, layout, updated_at) VALUES (?1, ?2, 1)",
                [task, room],
            )
        })
        .await
        .unwrap();
    }

    async fn one(&self, section: &str, record: &str, title: &str) -> Value {
        self.all(&[section])
            .await
            .into_iter()
            .find(|r| r["record"] == record && r["title"] == title)
            .unwrap_or_else(|| panic!("{record} {title} not found"))
    }
}

fn counts(t: &Value, record: &str) -> [u64; 5] {
    ["created", "updated", "unchanged", "conflicts", "failed"]
        .map(|k| t["counts"][record][k].as_u64().unwrap_or_default())
}

fn secret() -> String {
    format!("{}_{}", "ghp", "a1".repeat(18))
}

/// 다른 시스템에서 온 것처럼 만든 자료 한 벌.
fn foreign() -> Value {
    let long: Vec<Value> = (1..=400)
        .map(|i| json!({"role": if i % 2 == 1 { "user" } else { "assistant" }, "text": format!("{i} {}", "가".repeat(120)), "at": if i <= 300 { "2026-12-15T01:00:00Z" } else { "2026-12-16T01:00:00Z" }}))
        .collect();
    json!([
        {"record": "run", "id": "agent:1", "task": "jira:OPS-12", "chat": "gpt:1", "state": "working", "note": "Renew", "started_at": "2026-12-15T02:00:00Z"},
        {"record": "task", "id": "jira:OPS-12", "title": "Renew the certificate", "body": format!("token {}", secret()), "status": "in_progress",
         "priority_level": "high", "due": "2026-12-20", "tags": ["ops"], "assignee": "@kim", "workspace": "acme", "source": "jira", "source_id": "OPS-12",
         "refs": [{"rel": "pr", "ref": "acme/web#3", "url": "https://github.com/acme/web/pull/3", "at": "2026-12-15T00:00:00Z"}],
         "activity": [{"action": "create", "actor": "kim", "at": "2026-12-14T00:00:00Z"}],
         "decision": {"action": "date", "until": "2026-12-18", "at": "2026-12-15T00:00:00Z"},
         "created_at": "2026-12-14T00:00:00Z", "updated_at": "2026-12-15T00:00:00Z"},
        {"record": "task", "kind": "comment", "id": "jira:c1", "title": "Started", "parent": "jira:OPS-12", "updated_at": "2026-12-15T00:00:00Z"},
        {"record": "chat", "id": "gpt:1", "title": "Renewal", "task": "jira:OPS-12", "started_at": "2026-12-15T01:00:00Z", "messages": long},
        {"record": "folder", "id": "jira:s1", "name": "Week 51", "kind": "Iteration", "kind_emoji": "🗓", "parent": "jira:e1", "workspace": "acme",
         "tasks": ["jira:OPS-12", "jira:gone"], "created_at": "2026-12-14T00:00:00Z", "updated_at": "2026-12-15T00:00:00Z"},
        {"record": "folder", "id": "jira:e1", "name": "Certificates", "kind": "epic", "workspace": "acme", "created_at": "2026-12-14T00:00:00Z", "updated_at": "2026-12-14T00:00:00Z"},
        {"record": "preview_comment", "id": "review:c1", "task": "jira:OPS-12", "n": 1, "body": "Add the renewal date", "file": "/tmp/report.md", "run": "agent:1",
         "quote": "expires soon", "sent_at": "2026-12-15T03:00:00Z", "sent_to": "run:agent:1", "answer_state": "addressed", "answer": "Added", "answered_at": "2026-12-15T04:00:00Z",
         "created_at": "2026-12-15T02:30:00Z"},
        {"record": "file", "id": "jira:f1", "name": "notes.txt", "mime": "text/plain", "task": "jira:OPS-12", "base64": "aGVsbG8="},
        {"record": "memory", "kind": "person", "source": "roster", "source_id": "kim", "title": "Kim",
         "identities": [{"source": "slack", "account_id": "U1", "handle": "kim"}]},
        {"record": "memory", "kind": "message", "source": "slack", "source_id": "C1/1", "title": "#ops", "body": "It expires on Friday", "created_at": "2026-12-15T00:00:00Z"},
        {"record": "memory_link", "from": "slack:C1/1", "to": "roster:kim", "rel": "from"},
        {"record": "memory_activity", "source": "slack", "source_event_id": "C1/1", "verb": "posted", "actor": "roster:kim", "object": "slack:C1/1", "occurred_at": "2026-12-15T00:00:00Z"},
        {"record": "vault_doc", "vault": "acme", "path": "knowledge/ops/cert.md", "text": "---\ntype: guide\nid: cert\ntitle: Certificate\n---\n\nRun certbot renew.\n"},
        {"record": "graph_edge", "from": "crm:acme", "to": "crm:billing", "rel": "related"},
        {"record": "graph_edge", "from": "crm:billing", "to": "acme/knowledge/ops/cert.md", "rel": "applies_to"},
        {"record": "graph_node", "id": "crm:acme", "title": "Acme", "description": "Customer since 2024", "tags": ["customer"]},
        {"record": "graph_node", "id": "crm:billing", "type": "system", "title": "Billing"},
        {"record": "knowledge", "id": "wiki:1", "title": "The certificate is renewed every three months", "type": "rule", "topic": "ops", "status": "confirmed", "decided_by": "kim", "decided_at": "2026-12-15T00:00:00Z"},
        {"record": "knowledge", "id": "wiki:2", "title": "Billing closes at midnight", "type": "fact"},
        {"record": "knowledge_judgment", "subject": "cand:wiki:2", "verdict": "candidate", "decided_by": "kim", "at": "2026-12-15T00:00:00Z"},
        {"record": "knowledge_conflict", "a": "cand:wiki:2", "b": "cand:wiki:1", "verdict": "unrelated", "stage": 1, "state": "resolved"},
        {"record": "note", "path": "ops/cert", "title": "Certificate", "body": "![](img-1.png)\n", "images": [{"name": "img-1.png", "base64": "aGk="}], "updated": "2026-12-15T00:00:00Z"},
    ])
}

#[tokio::test(flavor = "multi_thread")]
async fn foreign_data_moves_to_another_home_and_back_without_copies() {
    let a = Home::new().await;
    let n = foreign().as_array().unwrap().len() as u64;
    let total = |t: &Value, k: &str| -> u64 {
        t["counts"]
            .as_object()
            .unwrap()
            .values()
            .filter_map(|c| c[k].as_u64())
            .sum()
    };

    let dry = a
        .call(
            "import_data",
            json!({"records": foreign(), "dry_run": true}),
        )
        .await;
    assert_eq!(dry["problems"], json!([]), "{dry}");
    assert_eq!(total(&dry, "created"), n, "{dry}");
    assert!(a.all(&[]).await.is_empty(), "dry run wrote something");

    let t = a.put(foreign()).await;
    assert_eq!(t["problems"], json!([]), "{t}");
    assert_eq!(total(&t, "created"), n, "{t}");
    let t = a.put(foreign()).await;
    assert_eq!(total(&t, "unchanged"), n, "{t}");

    let task = a.one("tasks", "task", "Renew the certificate").await;
    assert_eq!(task["body"], "token [REDACTED]");
    assert_eq!(task["decision"]["until"], "2026-12-18");
    assert_eq!(task["assignee"], "kim");
    let run = &a.all(&["runs"]).await[0];
    assert_eq!(
        (&run["state"], &run["task"]),
        (&json!("stopped"), &task["id"])
    );
    let tasks = a.all(&["tasks"]).await;
    let of =
        |record: &str| -> Vec<&Value> { tasks.iter().filter(|r| r["record"] == record).collect() };
    let folders = of("folder");
    assert_eq!(folders[0]["name"], "Certificates", "부모가 먼저 나온다");
    assert_eq!(folders[1]["parent"], folders[0]["id"]);
    assert_eq!(folders[1]["kind"], "Iteration");
    assert_eq!(folders[1]["tasks"], json!([task["id"]]));
    let note = of("preview_comment")[0];
    assert_eq!(
        (&note["task"], &note["run"], &note["file"]),
        (&task["id"], &run["id"], &json!("/tmp/report.md"))
    );
    assert_eq!(
        note["sent_to"],
        format!("run:{}", run["id"].as_str().unwrap())
    );
    let comment = a.one("tasks", "task", "Started").await;
    assert_eq!(comment["parent"], task["id"]);
    let names: Vec<String> =
        a.t.ctx
            .config()
            .workspaces
            .iter()
            .map(|w| w.name.clone())
            .collect();
    assert!(names.contains(&"acme".to_string()), "{names:?}");

    // 긴 대화는 여러 레코드로 나뉘어도 메시지가 모두 이어진다
    let chats = a.all(&["chats"]).await;
    assert!(chats.len() > 1);
    let seqs: Vec<i64> = chats
        .iter()
        .flat_map(|c| c["messages"].as_array().unwrap())
        .map(|m| m["seq"].as_i64().unwrap())
        .collect();
    assert_eq!(seqs, (1..=400).collect::<Vec<_>>());

    // 확정 지식은 문서가 되고, 관계는 출발 문서에 적힌다
    let rule = a
        .one(
            "knowledge",
            "knowledge",
            "The certificate is renewed every three months",
        )
        .await;
    assert_eq!(
        (&rule["status"], &rule["decided_by"]),
        (&json!("confirmed"), &json!("kim"))
    );
    let docs = a.all(&["vault"]).await;
    let text = |p: &str| {
        docs.iter()
            .find(|d| d["path"].as_str().unwrap().ends_with(p))
            .unwrap_or_else(|| panic!("{p} in {docs:#?}"))["text"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert!(text(rule["doc"].as_str().unwrap()).contains("by: kim"));
    assert!(text("imported/billing.md").contains("rel: applies_to"));
    let edges: Vec<Value> = a
        .all(&["graph"])
        .await
        .into_iter()
        .filter(|r| r["kind"] == "rel")
        .collect();
    assert!(edges.iter().any(|e| e["rel"] == "applies_to" && e["to"].as_str().unwrap().ends_with("ops/cert.md")), "{edges:#?}");

    // 색인이 한 번 돌면 찾을 수 있다
    a.index.run_once().await.unwrap();
    let rpc = tting_task_manager_app::rpc(a.t.ctx.clone());
    for (q, section) in [
        ("certificate", "tasks"),
        ("399", "chats"),
        ("certificate", "pages"),
    ] {
        let found = rpc.call("app.search", json!({"q": q})).await.unwrap();
        let hits = found["sections"][section].as_array().map_or(0, Vec::len);
        assert!(hits > 0, "{q} {section}: {found}");
    }

    // 다른 컴퓨터로
    let out = tempfile::tempdir().unwrap();
    let file = a.call("export_data", json!({"dir": out.path()})).await;
    assert_eq!(file["missing_files"], json!([]));
    let folder = std::path::PathBuf::from(file["path"].as_str().unwrap());
    let name = folder.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        name.starts_with("tting-task-manager-") && !name.ends_with(".part"),
        "{name}"
    );
    let read = |rel: &str| std::fs::read_to_string(folder.join(rel)).unwrap_or_default();
    assert!(read("README.md").starts_with("# tting-task-manager data folder"));
    let schema: Value = serde_json::from_str(&read("schema.json")).unwrap();
    assert_eq!(schema["$defs"].as_object().unwrap().len(), 16);
    let m: Value = serde_json::from_str(&read("manifest.json")).unwrap();
    assert_eq!(
        (
            &m["format"],
            &m["version"],
            &m["timezone"],
            &m["counts"]["task"]
        ),
        (
            &json!("tting-task-manager-data"),
            &json!(2),
            &json!("Asia/Seoul"),
            &json!(2)
        )
    );
    assert!(m["exported_at"].as_str().unwrap().starts_with("20"), "{m}");
    // 만든 날 폴더에 들어간다. 대화는 날마다 나뉜다
    let lines = |rel: &str| -> Vec<Value> {
        read(rel)
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    };
    let titles =
        |rel: &str| -> Vec<Value> { lines(rel).iter().map(|r| r["title"].clone()).collect() };
    assert_eq!(
        titles("records/2026-12-14/task.jsonl"),
        [json!("Renew the certificate")]
    );
    assert_eq!(titles("records/2026-12-15/task.jsonl"), [json!("Started")]);
    let msgs = |rel: &str| -> usize {
        lines(rel)
            .iter()
            .map(|c| c["messages"].as_array().unwrap().len())
            .sum()
    };
    assert_eq!(
        (
            msgs("records/2026-12-15/chat.jsonl"),
            msgs("records/2026-12-16/chat.jsonl")
        ),
        (300, 100)
    );
    for kind in ["memory_link", "graph_node", "graph_edge"] {
        assert!(
            !lines(&format!("records/undated/{kind}.jsonl")).is_empty(),
            "{kind}"
        );
    }
    let b = Home::new().await;
    let t = b.call("import_data", json!({"path": file["path"]})).await;
    assert_eq!(t["problems"], json!([]), "{t}");
    for s in [
        "tasks",
        "chats",
        "runs",
        "memory",
        "vault",
        "knowledge",
        "graph",
        "notes",
        "files",
    ] {
        let strip = |list: Vec<Value>| -> Vec<Value> {
            let mut list: Vec<Value> = list
                .into_iter()
                .map(|mut r| {
                    let m = r.as_object_mut().unwrap();
                    if s == "files" {
                        m.remove("path");
                    }
                    // 문서 파일이 그 컴퓨터에 생긴 때
                    if s == "vault" {
                        m.remove("created_at");
                        m.remove("updated_at");
                    }
                    for i in m
                        .get_mut("images")
                        .and_then(Value::as_array_mut)
                        .into_iter()
                        .flatten()
                    {
                        i.as_object_mut().unwrap().remove("path");
                    }
                    r
                })
                .collect();
            list.sort_by_key(Value::to_string);
            list
        };
        let (x, y) = (strip(a.all(&[s]).await), strip(b.all(&[s]).await));
        assert!(!x.is_empty(), "{s}");
        assert_eq!(x, y, "{s}");
    }
    let f = &b.all(&["files"]).await[0];
    assert_eq!(
        std::fs::read(f["path"].as_str().unwrap()).unwrap(),
        b"hello"
    );

    let t = b.call("import_data", json!({"path": file["path"]})).await;
    for k in ["created", "updated", "conflicts", "failed"] {
        assert_eq!(total(&t, k), 0, "{k}: {t}");
    }
    // 묶음을 만들고 푼 임시 폴더는 남지 않는다
    let left = std::fs::read_dir(b.t.paths().data_dir().join("transfer"))
        .unwrap()
        .count();
    assert_eq!(left, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn newer_copy_wins_and_the_same_ticket_is_one_task() {
    let a = Home::new().await;
    let task = |id: &str, title: &str, at: &str| json!({"record": "task", "id": id, "title": title, "source": "linear", "source_id": "ENG-1", "updated_at": at});
    a.put(json!([task("x:1", "Old", "2026-12-15T00:00:00Z")]))
        .await;

    // 다른 곳에서 같은 티켓을 다른 id 로 들고 온다
    let t = a
        .put(json!([
            task("y:9", "New", "2026-12-16T00:00:00Z"),
            {"record": "chat", "id": "y:c", "task": "y:9", "messages": [{"role": "user", "text": "hi"}]},
        ]))
        .await;
    assert_eq!(counts(&t, "task"), [0, 1, 0, 0, 0], "{t}");
    let tasks = a.all(&["tasks"]).await;
    assert_eq!((tasks.len(), &tasks[0]["title"]), (1, &json!("New")));
    assert_eq!(a.all(&["chats"]).await[0]["task"], tasks[0]["id"]);
    // 나중 묶음에서도 그 id 가 같은 할 일을 가리킨다
    let t = a
        .put(json!([{"record": "run", "id": "y:r", "task": "y:9", "state": "done"}]))
        .await;
    assert_eq!(counts(&t, "run"), [1, 0, 0, 0, 0], "{t}");

    let old = json!([task("x:1", "Older", "2026-12-14T00:00:00Z")]);
    assert_eq!(counts(&a.put(old.clone()).await, "task"), [0, 0, 1, 0, 0]);
    let undated = json!([{"record": "task", "id": "x:1", "title": "Undated", "source": "linear", "source_id": "ENG-1"}]);
    assert_eq!(counts(&a.put(undated).await, "task"), [0, 0, 0, 1, 0]);
    let t = a
        .call("import_data", json!({"records": old, "mode": "overwrite"}))
        .await;
    assert_eq!(counts(&t, "task"), [0, 1, 0, 0, 0]);
    assert_eq!(a.all(&["tasks"]).await[0]["title"], "Older");
    let kept = std::fs::read_dir(a.t.paths().backup_dir())
        .unwrap()
        .flatten()
        .find(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("before-import-")
        })
        .unwrap();
    assert!(kept.path().join("app.sqlite").is_file());

    let doc = |text: &str| json!([{"record": "vault_doc", "vault": "default", "path": "knowledge/a.md", "text": text}]);
    a.put(doc("---\ntype: guide\n---\n\none\n")).await;
    let two = doc("---\ntype: guide\n---\n\ntwo\n");
    assert_eq!(
        counts(&a.put(two.clone()).await, "vault_doc"),
        [0, 0, 0, 1, 0]
    );
    let add = a
        .call("import_data", json!({"records": two, "mode": "add_only"}))
        .await;
    assert_eq!(counts(&add, "vault_doc"), [0, 0, 1, 0, 0]);
    a.call("import_data", json!({"records": two, "mode": "overwrite"}))
        .await;
    assert!(
        a.all(&["vault"])
            .await
            .iter()
            .any(|d| d["text"].as_str().unwrap().contains("two"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ids_inside_records_follow_the_copy_that_is_already_here() {
    let (a, b) = (Home::new().await, Home::new().await);
    let me = json!({"record": "memory", "kind": "person", "source": "roster", "source_id": "me", "title": "Me"});
    a.put(json!([me])).await;
    let theirs = a.all(&["memory"]).await[0]["id"].clone();
    // b 의 나는 다른 id 다
    b.put(json!([{"record": "memory", "id": "01KZZZZZZZZZZZZZZZZZZZZZZZ", "kind": "person", "source": "roster", "source_id": "me", "title": "Me"}]))
        .await;
    let mine = b.all(&["memory"]).await[0]["id"].clone();
    assert_ne!(mine, theirs);

    a.put(json!([
        {"record": "memory", "kind": "issue", "source": "linear", "source_id": "ENG-1", "title": "Issue", "meta": {"assignee": theirs}},
        {"record": "memory_link", "from": "linear:ENG-1", "to": "roster:me", "rel": "assigned_to"},
        {"record": "task", "kind": "comment", "id": "c:1", "title": "note", "parent": "t:1"},
        {"record": "task", "id": "t:1", "title": "Task", "source": "linear", "source_id": "ENG-1"},
    ]))
    .await;
    b.put(json!([{"record": "task", "id": "u:1", "title": "Task", "source": "linear", "source_id": "ENG-1"}]))
        .await;
    let file = a.call("export_data", json!({})).await;
    let t = b.call("import_data", json!({"path": file["path"]})).await;
    assert_eq!(counts(&t, "memory_link"), [1, 0, 0, 0, 0], "{t}");

    let issue = b.one("memory", "memory", "Issue").await;
    assert_eq!(issue["meta"]["assignee"], mine);
    assert!(
        b.all(&["memory"])
            .await
            .iter()
            .any(|r| r["record"] == "memory_link" && r["to"] == mine)
    );
    let (task, comment) = (
        b.one("tasks", "task", "Task").await,
        b.one("tasks", "task", "note").await,
    );
    assert_eq!(comment["parent"], task["id"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_records_and_bundles_are_refused_one_by_one() {
    let a = Home::new().await;
    let t = a
        .put(json!([
            {"record": "task", "id": "t:1", "title": "Good"},
            {"record": "task", "id": "t:2", "title": "Bad", "status": "doing"},
            {"record": "cow", "id": "c"},
            {"record": "run", "id": "r:1", "task": "t:404", "state": "done"},
            {"record": "vault_doc", "vault": "default", "path": "../../config.yml.md", "text": "x"},
            {"record": "note", "path": "../up", "title": "x"},
            {"record": "graph_edge", "from": "n:1", "to": "n:2"},
            {"record": "vault_doc", "vault": "default", "path": "knowledge/plain.md", "text": "no front matter"},
            {"record": "graph_node", "id": "n:3", "title": "Node"},
            {"record": "graph_edge", "from": "n:3", "to": "default/knowledge/plain.md"},
            {"record": "memory_link", "from": "slack:1", "to": "slack:2", "rel": "related"},
        ]))
        .await;
    assert_eq!(counts(&t, "task"), [1, 0, 0, 0, 0]);
    assert_eq!(t["invalid"], 2);
    for (k, n) in [
        ("run", 1),
        ("vault_doc", 1),
        ("note", 1),
        ("graph_edge", 2),
        ("memory_link", 1),
    ] {
        assert_eq!(counts(&t, k)[4], n, "{k}: {t}");
    }
    let why = t["problems"].to_string();
    assert!(
        why.contains("`status` must be one of backlog") && why.contains("task t:404 is not here"),
        "{why}"
    );
    assert!(!a.t.paths().home.join("config.yml.md").exists());

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("b.jsonl");
    std::fs::write(
        &path,
        "{\"record\":\"note\",\"path\":\"a\",\"title\":\"A\"}\n",
    )
    .unwrap();
    let t = a
        .call("import_data", json!({"path": path, "sections": ["tasks"]}))
        .await;
    assert_eq!(t["counts"], json!({}));
    let t = a.call("import_data", json!({"path": path})).await;
    assert_eq!(counts(&t, "note"), [1, 0, 0, 0, 0]);

    let folder = dir.path().join("bundle");
    std::fs::create_dir_all(folder.join("records")).unwrap();
    std::fs::write(
        folder.join("manifest.json"),
        r#"{"format":"tting-task-manager-data","version":3}"#,
    )
    .unwrap();
    let e = a
        .try_call("import_data", json!({"path": folder}))
        .await
        .unwrap_err();
    assert!(e.contains("version 3 is not supported"), "{e}");
    for bad in [
        json!({}),
        json!({"path": "/nope.jsonl"}),
        json!({"path": "/etc/hosts"}),
        json!({"records": [], "mode": "x"}),
    ] {
        assert!(a.try_call("import_data", bad).await.is_err());
    }
    assert!(
        a.try_call("export_data", json!({"sections": ["cows"]}))
            .await
            .is_err()
    );

    let s = a.call("get_data_schema", json!({})).await;
    assert_eq!(s["records"].as_array().unwrap().len(), 16);
    let s = a.call("get_data_schema", json!({"record": "chat"})).await;
    assert_eq!(s["required"], json!(["record", "id"]));
}

#[tokio::test(flavor = "multi_thread")]
async fn days_can_be_picked_and_a_folder_made_by_a_script_is_checked() {
    let a = Home::new().await;
    let task =
        |id: &str, made: &str| json!({"record": "task", "id": id, "title": id, "created_at": made});
    a.put(json!([
        task("x:1", "2026-12-09T23:00:00Z"),
        task("x:2", "2026-12-11T00:00:00Z"),
        task("x:3", "2026-12-13T00:00:00Z"),
        {"record": "memory", "kind": "message", "source": "s", "source_id": "1", "title": "a"},
        {"record": "memory", "kind": "message", "source": "s", "source_id": "2", "title": "b"},
        {"record": "memory_link", "from": "s:1", "to": "s:2", "rel": "related"},
    ]))
    .await;
    let out = tempfile::tempdir().unwrap();
    let v = a
        .call(
            "export_data",
            json!({"dir": out.path(), "sections": ["tasks", "memory"], "from": "2026-12-10", "until": "2026-12-12"}),
        )
        .await;
    let dir = std::path::PathBuf::from(v["path"].as_str().unwrap());
    let mut days: Vec<String> = std::fs::read_dir(dir.join("records"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    days.sort();
    assert_eq!(
        days,
        ["2026-12-10", "2026-12-11"],
        "x:1 is 12-10 in Seoul; undated is left out"
    );
    let m: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(
        m["range"],
        json!({"from": "2026-12-10", "until": "2026-12-12"})
    );
    assert_eq!(m["days"], json!({"2026-12-10": 1, "2026-12-11": 1}));
    for bad in [
        json!({"dir": "relative/path"}),
        json!({"from": "2026-12-12", "until": "2026-12-10"}),
        json!({"from": "12/10"}),
    ] {
        assert!(a.try_call("export_data", bad).await.is_err());
    }

    // AI 가 만든 폴더: 설명서와 스키마를 받고, 스크립트가 날짜 폴더를 채운다
    let work = out.path().join("from-tracker");
    let p = a.call("prepare_data_folder", json!({"dir": work})).await;
    assert_eq!(
        p["files"],
        json!(["README.md", "schema.json", "manifest.json", "records/"])
    );
    for f in ["README.md", "schema.json", "manifest.json"] {
        assert!(work.join(f).is_file(), "{f}");
    }
    let day = work.join("records/2026-12-10");
    std::fs::create_dir_all(&day).unwrap();
    let lines = [
        task("tracker:1", "2026-12-10T09:00:00+09:00"),
        task("tracker:2", "2026-12-11T09:00:00+09:00"),
    ];
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    std::fs::write(day.join("task.jsonl"), text).unwrap();
    let t = a
        .call("import_data", json!({"path": work, "dry_run": true}))
        .await;
    assert_eq!(counts(&t, "task"), [2, 0, 0, 0, 0], "{t}");
    assert_eq!(t["warned"], 1, "{t}");
    let w = &t["warnings"][0];
    assert_eq!(w["id"], "records/2026-12-10/task.jsonl:2");
    assert!(
        w["reason"]
            .as_str()
            .unwrap()
            .contains("records/2026-12-11/"),
        "{w}"
    );
    // 이미 있는 manifest 는 두고 설명서만 새로 쓴다
    std::fs::write(
        work.join("manifest.json"),
        r#"{"format":"tting-task-manager-data","version":2,"made_by":"convert.py"}"#,
    )
    .unwrap();
    a.call("prepare_data_folder", json!({"dir": work})).await;
    assert!(
        std::fs::read_to_string(work.join("manifest.json"))
            .unwrap()
            .contains("convert.py")
    );
    assert!(
        a.try_call("prepare_data_folder", json!({"dir": "rel"}))
            .await
            .is_err()
    );

    // 버전 1 폴더도 읽는다
    let old = out.path().join("v1");
    std::fs::create_dir_all(old.join("records")).unwrap();
    std::fs::write(
        old.join("manifest.json"),
        r#"{"format":"tting-task-manager-data","version":1}"#,
    )
    .unwrap();
    std::fs::write(
        old.join("records/task.jsonl"),
        format!("{}\n", task("old:1", "2026-01-01T00:00:00Z")),
    )
    .unwrap();
    let t = a.call("import_data", json!({"path": old})).await;
    assert_eq!(counts(&t, "task"), [1, 0, 0, 0, 0], "{t}");

    // 다른 형식 이름은 거절한다
    let other = out.path().join("other");
    std::fs::create_dir_all(other.join("records")).unwrap();
    std::fs::write(
        other.join("manifest.json"),
        json!({"format": "other-data", "version": 1}).to_string(),
    )
    .unwrap();
    assert!(
        a.try_call("import_data", json!({"path": other}))
            .await
            .is_err()
    );

    // 설정 화면 RPC: 바꾸는 일은 화면에서 누른 것만 받는다
    let rpc = tting_task_manager_exchange::rpc(a.t.ctx.clone());
    let info = rpc.call("data.info", json!({})).await.unwrap();
    assert!(info["default_dir"].as_str().is_some_and(|d| !d.is_empty()));
    let dry = rpc
        .call("data.import", json!({"path": work, "dry_run": true}))
        .await
        .unwrap();
    assert_eq!(dry["dry_run"], true);
    for (m, args) in [
        ("data.import", json!({"path": work})),
        ("data.export", json!({"dir": out.path()})),
        ("data.prepare", json!({"dir": work})),
    ] {
        assert!(rpc.call(m, args).await.is_err(), "{m}");
    }
}

/// 이미 있는 폴더는 이름과 자리로 알아보고, 할 일은 여기서 넣어 둔 폴더에 남는다.
#[tokio::test(flavor = "multi_thread")]
async fn folders_meet_the_ones_already_here() {
    let a = Home::new().await;
    let at = "2026-12-14T00:00:00Z";
    a.put(json!([
        {"record": "task", "id": "x:1", "title": "One", "updated_at": at},
        {"record": "task", "id": "x:2", "title": "Two", "updated_at": at},
        {"record": "folder", "id": "x:f", "name": "Release", "tasks": ["x:1"], "updated_at": at},
        {"record": "folder", "id": "x:g", "name": "Later", "updated_at": at},
    ]))
    .await;
    let again = json!([
        {"record": "folder", "id": "y:f", "name": "Release", "tasks": ["x:2"], "updated_at": at},
        {"record": "folder", "id": "y:g", "name": "Later", "tasks": ["x:1"], "updated_at": at},
    ]);
    let t = a.put(again.clone()).await;
    assert_eq!(counts(&t, "folder"), [0, 1, 1, 0, 0], "{t}");
    let names = |v: Vec<Value>| -> Vec<(String, usize)> {
        let folder = |r: &&Value| r["record"] == "folder";
        let one = |r: &Value| {
            let n = r["tasks"].as_array().map_or(0, Vec::len);
            (r["name"].as_str().unwrap().to_string(), n)
        };
        let mut l: Vec<_> = v.iter().filter(folder).map(one).collect();
        l.sort();
        l
    };
    let kept = [("Later".to_string(), 0), ("Release".to_string(), 2)];
    assert_eq!(names(a.all(&["tasks"]).await), kept);

    let over = json!({"records": again, "mode": "overwrite"});
    a.call("import_data", over).await;
    let moved = [("Later".to_string(), 1), ("Release".to_string(), 1)];
    assert_eq!(names(a.all(&["tasks"]).await), moved);
}

/// 주제는 이름으로, 맡긴 일은 부모 대화의 id 로 옮긴다.
#[tokio::test(flavor = "multi_thread")]
async fn topics_and_delegated_chats_keep_their_place() {
    let a = Home::new().await;
    let hi = json!([{"role": "user", "text": "hi", "at": "2026-12-15T01:00:00Z"}]);
    let t = a
        .put(json!([
            {"record": "chat", "id": "gpt:p", "title": "Event", "topic": "Autumn event", "messages": hi},
            {"record": "chat", "id": "gpt:c", "title": "Prices", "topic": "Autumn event", "parent": "gpt:p", "role": "research", "messages": hi},
        ]))
        .await;
    assert_eq!(t["problems"], json!([]), "{t}");
    let out = a.all(&["chats"]).await;
    let of = |v: &[Value], title: &str| v.iter().find(|c| c["title"] == title).unwrap().clone();
    assert_eq!(of(&out, "Prices")["parent"], of(&out, "Event")["id"]);

    // 나눠 둔 칸의 배치도 함께 옮긴다: 주제의 것은 거기 열린 대화에, 할 일 방의 것은 할 일에 실린다
    a.put(json!([{"record": "task", "id": "gpt:t", "title": "Venue"}]))
        .await;
    let task = a.one("tasks", "task", "Venue").await["id"].clone();
    let pane = |id: &Value| json!({"open": format!("chat:{}", id.as_str().unwrap())});
    let (chats, room) = (pane(&of(&out, "Event")["id"]), json!({"open": "run:R1"}));
    a.lay_out(&chats, &task, &room).await;
    let out = a.all(&["tasks", "chats"]).await;
    assert_eq!(of(&out, "Event")["topic_layout"], chats);
    assert!(of(&out, "Prices")["topic_layout"].is_null());
    assert_eq!(of(&out, "Venue")["layout"], room);

    let b = Home::new().await;
    b.put(json!(out)).await;
    let moved = b.all(&["tasks", "chats"]).await;
    assert_eq!(of(&moved, "Event")["topic_layout"], chats);
    assert_eq!(of(&moved, "Venue")["layout"], room);
    let child = of(&moved, "Prices");
    assert_eq!(child["topic"], "Autumn event");
    assert_eq!(child["role"], "research");
    assert_eq!(child["parent"], of(&moved, "Event")["id"]);
}
