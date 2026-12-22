//! 결과물 미리 보기 · 코멘트 DB 시험. 엔진은 가짜.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{ToolCtx, ToolRegistry};
use tting_task_manager_runs::fake::FakeDriver;
use tting_task_manager_runs::{model, service, service_with};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;
use tting_task_manager_testkit::TestCtx;

struct Env {
    ctx: Arc<Ctx>,
    fake: Arc<FakeDriver>,
    reg: ToolRegistry,
    rpc: Rpc,
    dir: tempfile::TempDir,
    _t: TestCtx,
}

const GIT_PROJECT: &str = "workspaces:\n  - name: acme\n    projects:\n      - name: web\n        git: { url: 'https://github.com/acme/web', branch: main }\n";

fn git(dir: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

async fn env() -> Env {
    let t = TestCtx::sqlite(GIT_PROJECT).await;
    let main = t.paths().project_git_main("acme", "web");
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    std::fs::write(main.join("README.md"), "x").unwrap();
    std::fs::write(main.join("app.ts"), "").unwrap();
    git(&main, &["add", "."]);
    git(&main, &["commit", "-q", "-m", "init"]);
    let ctx = t.ctx.clone();
    let fake = Arc::new(FakeDriver::default());
    service_with(&ctx, fake.clone(), Duration::from_millis(200));
    let mut reg = ToolRegistry::new("tting-task-manager", &["app-sessions/app-mcp-tools-runs"]);
    tting_task_manager_runs::tools(ctx.clone(), &mut reg).unwrap();
    Env {
        rpc: tting_task_manager_runs::rpc(ctx.clone()),
        ctx,
        fake,
        reg,
        dir: tempfile::tempdir().unwrap(),
        _t: t,
    }
}

impl Env {
    fn file(&self, name: &str, body: &[u8]) -> PathBuf {
        let p = self.dir.path().join(name);
        std::fs::write(&p, body).unwrap();
        p
    }

    async fn call(&self, method: &str, args: Value) -> AppResult<Value> {
        self.rpc.call(method, args).await
    }

    async fn tool(&self, name: &str, args: Value, session: &str) -> AppResult<Value> {
        let tc = ToolCtx {
            session_id: Some(session.into()),
            ..Default::default()
        };
        self.reg.call(name, args, tc).await.map(|o| o.result)
    }
}

async fn task(ctx: &Arc<Ctx>, title: &str) -> String {
    tting_task_manager_app::tasks::create(
        ctx.app_sqlite().unwrap(),
        tting_task_manager_app::tasks::NewTask {
            title: title.into(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .id
}

/// 할 일 하나에 Run 하나(세션 있음)와 할 일 대화 하나.
async fn room(e: &Env, title: &str) -> (String, model::Run, String) {
    let t = task(&e.ctx, title).await;
    let r = e
        .reg
        .call(
            "run_request",
            json!({"ref": format!("#{t}"), "note": "카드 시안과 명세", "role": "pm"}),
            ToolCtx::default(),
        )
        .await
        .unwrap()
        .result;
    service(&e.ctx).tick().await.unwrap();
    let run = model::get(e.ctx.app_sqlite().unwrap(), r["run"].as_str().unwrap())
        .await
        .unwrap();
    let chat =
        tting_task_manager_chat::create_room(&e.ctx, Some(&format!("#{t}")), None, None, None)
            .await
            .unwrap();
    (t, run, chat.id)
}

async fn wrote(e: &Env, session: &str, tool: &str, path: &Path, small: bool) -> i64 {
    let p = path.to_string_lossy().to_string();
    let input = if small {
        json!({"file_path": p})
    } else {
        Value::Null
    };
    tting_task_manager_chat::store::add_message(
        e.ctx.app_sqlite().unwrap(),
        session,
        "tool",
        Some(&format!("{tool}: {p}")),
        json!({"tool": {"id": format!("t-{p}"), "name": tool, "input": input, "done": true}}),
    )
    .await
    .unwrap()
}

fn by_name<'a>(items: &'a Value, name: &str) -> &'a Value {
    items["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("{name} not in {items}"))
}

#[tokio::test]
async fn outputs_are_found_handed_and_shown() {
    let e = env().await;
    let (t, run, chat) = room(&e, "전환율 카드").await;
    let rs = run.session_id.clone().unwrap();
    let doc = e.file("notes.md", b"# Notes\n\nOption A.\n");
    let html = e.file(
        "card.html",
        b"<p data-addressed=\"c1\">hi</p><script>alert(1)</script>",
    );
    let png = e.file("chart.png", b"\x89PNG\r\n\x1a\nxxxx");
    let pdf = e.file("spec.pdf", b"%PDF-1.4\n%%EOF\n");
    let code = e.file("main.rs", b"fn main() {}");
    let seq = wrote(&e, &chat, "Write", &doc, false).await;
    wrote(&e, &rs, "Edit", &html, true).await;
    wrote(&e, &rs, "Write", &code, true).await;
    wrote(&e, &rs, "Bash", &png, true).await;

    let list = e
        .call("preview.list", json!({"task": format!("#{t}")}))
        .await
        .unwrap();
    assert_eq!(list["items"].as_array().unwrap().len(), 2, "{list}");
    let d = by_name(&list, "notes.md");
    assert_eq!(d["kind"], "doc");
    assert_eq!(d["origin"], "found");
    assert_eq!(d["session_id"], json!(chat));
    assert!(d["run_id"].is_null());
    assert_eq!(d["seq"], json!(seq));
    assert_eq!(d["exists"], true);
    let h = by_name(&list, "card.html");
    assert_eq!(h["run_id"], json!(run.id));

    // Run 이 넘긴 것 · 할 일 대화가 넘긴 것
    e.tool(
        "run_draft",
        json!({"run": run.id, "title": "명세", "body": "b", "outputs": [pdf.to_string_lossy()]}),
        &rs,
    )
    .await
    .unwrap();
    let bad = e
        .tool(
            "run_done",
            json!({"run": run.id, "summary": "s", "outputs": ["relative/x.md"]}),
            &rs,
        )
        .await;
    assert!(matches!(bad, Err(AppError::Invalid(_))), "{bad:?}");
    let added = e
        .tool("preview_add", json!({"path": png.to_string_lossy()}), &chat)
        .await
        .unwrap();
    assert_eq!(added["kind"], "image");
    let none = e
        .tool(
            "preview_add",
            json!({"path": e.file("data.bin", b"\0").to_string_lossy()}),
            &chat,
        )
        .await;
    assert!(matches!(none, Err(AppError::Invalid(_))));

    let list = e
        .call("preview.list", json!({"task": format!("#{t}")}))
        .await
        .unwrap();
    assert_eq!(list["items"].as_array().unwrap().len(), 4, "{list}");
    let p = by_name(&list, "spec.pdf");
    assert_eq!(
        (p["origin"].as_str(), p["run_id"].as_str()),
        (Some("handed"), Some(run.id.as_str()))
    );
    let i = by_name(&list, "chart.png");
    assert_eq!(i["session_id"], json!(chat));

    // 내용
    let g = e.call("preview.get", json!({"id": d["id"]})).await.unwrap();
    assert!(g["text"].as_str().unwrap().contains("Option A"));
    let g = e.call("preview.get", json!({"id": h["id"]})).await.unwrap();
    assert!(!g["html"].as_str().unwrap().contains("<script"));
    assert_eq!(g["addressed"], json!(["c1"]));
    let f = e
        .call("preview.file", json!({"id": i["id"]}))
        .await
        .unwrap();
    assert!(
        f["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    assert!(
        e.call("preview.file", json!({"id": d["id"]}))
            .await
            .is_err()
    );
    let path = e
        .call("preview.path", json!({"id": p["id"]}))
        .await
        .unwrap();
    assert_eq!(path["path"], json!(pdf.to_string_lossy()));
}

#[tokio::test]
async fn comments_go_to_their_makers_and_come_back_answered() {
    let e = env().await;
    let (t, run, chat) = room(&e, "보내기").await;
    let rs = run.session_id.clone().unwrap();
    let doc = e.file("notes.md", b"pp or %?\n");
    let png = e.file("chart.png", b"\x89PNG\r\n\x1a\n");
    let html = e.file("card.html", b"<div data-anchor=\"card\">x</div>");
    wrote(&e, &chat, "Write", &doc, true).await;
    wrote(&e, &rs, "Write", &png, true).await;
    wrote(&e, &rs, "Write", &html, true).await;
    let list = e
        .call("preview.list", json!({"task": format!("#{t}")}))
        .await
        .unwrap();
    let (d, i, h) = (
        by_name(&list, "notes.md")["id"].clone(),
        by_name(&list, "chart.png")["id"].clone(),
        by_name(&list, "card.html")["id"].clone(),
    );

    let c1 = e
        .call(
            "preview.add",
            json!({"preview": d, "anchor": "L1", "quote": "pp or %", "body": "pp 로"}),
        )
        .await
        .unwrap();
    let c2 = e
        .call(
            "preview.add",
            json!({"preview": i, "rect": [0.6, 0.12, 0, 0], "mark": "text", "body": "토요일 막대만 accent"}),
        )
        .await
        .unwrap();
    let c3 = e
        .call(
            "preview.add",
            json!({"preview": h, "anchor": "card", "body": "크게"}),
        )
        .await
        .unwrap();
    assert_eq!(
        (c1["n"].as_i64(), c2["n"].as_i64(), c3["n"].as_i64()),
        (Some(1), Some(2), Some(3))
    );
    assert_eq!(c2["rect"], json!([0.6, 0.12, 0.0, 0.0]));
    assert!(
        e.call(
            "preview.add",
            json!({"preview": i, "mark": "circle", "body": "x"})
        )
        .await
        .is_err()
    );
    // 옛 { run } 코멘트는 그 Run 의 시안 HTML 로
    e.tool(
        "run_draft",
        json!({"run": run.id, "title": "시안", "body": "b", "preview": html.to_string_lossy()}),
        &rs,
    )
    .await
    .unwrap();
    let legacy = e
        .call(
            "preview.add",
            json!({"run": run.id, "anchor": "card", "body": "여백"}),
        )
        .await
        .unwrap();
    assert_eq!(legacy["preview_id"], h);

    let edited = e
        .call("preview.edit", json!({"id": c3["id"], "body": "더 크게"}))
        .await
        .unwrap();
    assert_eq!(edited["body"], "더 크게");
    e.call("preview.remove", json!({"id": legacy["id"]}))
        .await
        .unwrap();
    let all = e
        .call("preview.comments", json!({"task": format!("#{t}")}))
        .await
        .unwrap();
    assert_eq!(all["items"].as_array().unwrap().len(), 3);
    let of_run = e
        .call("preview.comments", json!({"run": run.id}))
        .await
        .unwrap();
    assert_eq!(of_run["items"].as_array().unwrap().len(), 2);

    // 만든 곳으로 나눠 보낸다: 그림 · HTML 은 Run, 문서는 할 일 대화
    let before = e.fake.sends.lock().unwrap().len();
    let shot = json!([{"comment": c2["id"], "file": "SHOT1"}]);
    let sent = e
        .call(
            "preview.send",
            json!({"task": format!("#{t}"), "to": "maker", "shots": shot}),
        )
        .await
        .unwrap();
    assert_eq!(sent["sent"], 3);
    let sends = e.fake.sends.lock().unwrap()[before..].to_vec();
    assert_eq!(sends.len(), 2);
    let to_run = sends.iter().find(|(s, _)| *s == rs).unwrap();
    assert!(
        to_run.1.contains("[Comments]") && to_run.1.contains(&png.to_string_lossy().to_string())
    );
    assert!(
        to_run
            .1
            .contains("- c2 text on image at (0.6, 0.12) [image attached]: 토요일 막대만 accent"),
        "{}",
        to_run.1
    );
    assert!(to_run.1.contains("- c3 [data-anchor=\"card\"]: 더 크게"));
    let to_chat = sends.iter().find(|(s, _)| *s == chat).unwrap();
    assert!(
        to_chat.1.contains("- c1 L1 \"pp or %\": pp 로"),
        "{}",
        to_chat.1
    );
    assert_eq!(*e.fake.files.lock().unwrap(), ["SHOT1"]);
    let metas = e.fake.metas.lock().unwrap().clone();
    let run_meta = &metas.iter().rev().find(|(s, _)| *s == rs).unwrap().1;
    assert_eq!(run_meta["run"], json!(run.id));
    assert_eq!(run_meta["comments"].as_array().unwrap().len(), 2);
    // 번호 순서: c2(그림) 다음 c3(HTML)
    assert_eq!(run_meta["comments"][0]["file"], "chart.png");
    assert_eq!(run_meta["comments"][1]["file"], "card.html");
    let all = e
        .call("preview.comments", json!({"task": format!("#{t}")}))
        .await
        .unwrap();
    for c in all["items"].as_array().unwrap() {
        assert!(c["sent_at"].is_string(), "{c}");
        let to = c["sent_to"].as_str().unwrap();
        assert!(
            to == format!("run:{}", run.id) || to == format!("chat:{chat}"),
            "{to}"
        );
    }
    assert!(matches!(
        e.call("preview.edit", json!({"id": c3["id"], "body": "x"}))
            .await,
        Err(AppError::Conflict(_))
    ));
    assert!(
        e.call("preview.send", json!({"task": format!("#{t}")}))
            .await
            .is_err(),
        "nothing left to send"
    );

    // 입력칸에서: 고른 코멘트 + 쓴 말 + 첨부를 한 곳에
    let c4 = e
        .call(
            "preview.add",
            json!({"preview": d, "quote": "pp", "body": "단위 표기"}),
        )
        .await
        .unwrap();
    let c5 = e
        .call(
            "preview.add",
            json!({"preview": h, "anchor": "card", "body": "그림자"}),
        )
        .await
        .unwrap();
    let r = e
        .call(
            "preview.send",
            json!({"task": format!("#{t}"), "to": format!("run:{}", run.id), "ids": [c4["id"]], "text": "반영해 줘", "files": ["F9"]}),
        )
        .await
        .unwrap();
    assert_eq!(r["to"], json!([format!("run:{}", run.id)]));
    let last = e.fake.sends.lock().unwrap().last().cloned().unwrap();
    assert!(last.1.starts_with("반영해 줘"), "{}", last.1);
    let meta = e.fake.metas.lock().unwrap().last().cloned().unwrap().1;
    assert_eq!(meta["said"], "반영해 줘");
    assert!(e.fake.files.lock().unwrap().contains(&"F9".to_string()));
    let left = e
        .call("preview.comments", json!({"preview": h}))
        .await
        .unwrap();
    let c5_now = left["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == c5["id"])
        .unwrap()
        .clone();
    assert!(c5_now["sent_at"].is_null(), "ids 에 없던 것은 남는다");
    assert!(
        e.call(
            "preview.send",
            json!({"task": format!("#{t}"), "to": "maker", "files": ["F1"], "ids": [c5["id"]], "text": "x"}),
        )
        .await
        .is_ok()
    );

    // AI 의 답
    let ans = e
        .tool(
            "comments_answer",
            json!({"items": [
                {"n": 2, "state": "addressed", "note": "토요일만 칠함"},
                {"n": 3, "state": "declined", "note": "카드 폭이 정해져 있어 못 키움"},
                {"n": 99, "state": "addressed", "note": "x"}
            ]}),
            &rs,
        )
        .await
        .unwrap();
    assert_eq!(ans["answered"], json!([2, 3]));
    assert_eq!(ans["missing"], json!([99]));
    let from_chat = e
        .tool(
            "comments_answer",
            json!({"items": [{"n": 1, "state": "addressed", "note": "pp 로 적음"}]}),
            &chat,
        )
        .await
        .unwrap();
    assert_eq!(from_chat["answered"], json!([1]));
    assert!(
        e.tool(
            "comments_answer",
            json!({"items": [{"n": 1, "state": "maybe", "note": "x"}]}),
            &chat
        )
        .await
        .is_err()
    );
    let all = e
        .call("preview.comments", json!({"task": format!("#{t}")}))
        .await
        .unwrap();
    let st = |n: i64| {
        all["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["n"] == n)
            .map(|c| (c["answer_state"].clone(), c["answer"].clone()))
            .unwrap()
    };
    assert_eq!(st(2), (json!("addressed"), json!("토요일만 칠함")));
    assert_eq!(st(3).0, json!("declined"));
}

#[tokio::test]
async fn merging_tasks_moves_outputs_and_joins_the_same_file() {
    let e = env().await;
    let (keep, _, keep_chat) = room(&e, "남길 일").await;
    let (gone, _, gone_chat) = room(&e, "합칠 일").await;
    let shared = e.file("shared.md", b"x");
    let own = e.file("own.md", b"y");
    wrote(&e, &keep_chat, "Write", &shared, true).await;
    wrote(&e, &gone_chat, "Write", &shared, true).await;
    wrote(&e, &gone_chat, "Write", &own, true).await;
    let kl = e
        .call("preview.list", json!({"task": format!("#{keep}")}))
        .await
        .unwrap();
    let gl = e
        .call("preview.list", json!({"task": format!("#{gone}")}))
        .await
        .unwrap();
    let on_shared = e
        .call(
            "preview.add",
            json!({"preview": by_name(&gl, "shared.md")["id"], "body": "a"}),
        )
        .await
        .unwrap();
    e.call(
        "preview.add",
        json!({"preview": by_name(&gl, "own.md")["id"], "body": "b"}),
    )
    .await
    .unwrap();
    e.call(
        "preview.add",
        json!({"preview": by_name(&kl, "shared.md")["id"], "body": "c"}),
    )
    .await
    .unwrap();
    e.call(
        "app.merge",
        json!({"keep": format!("#{keep}"), "merge": [format!("#{gone}")]}),
    )
    .await
    .unwrap();
    let kl2 = e
        .call("preview.list", json!({"task": format!("#{keep}")}))
        .await
        .unwrap();
    assert_eq!(kl2["items"].as_array().unwrap().len(), 2, "{kl2}");
    let cs = e
        .call("preview.comments", json!({"task": format!("#{keep}")}))
        .await
        .unwrap();
    let cs = cs["items"].as_array().unwrap();
    assert_eq!(cs.len(), 3);
    let moved = cs.iter().find(|c| c["id"] == on_shared["id"]).unwrap();
    assert_eq!(moved["preview_id"], by_name(&kl, "shared.md")["id"]);
    let mut ns: Vec<i64> = cs.iter().map(|c| c["n"].as_i64().unwrap()).collect();
    ns.sort();
    ns.dedup();
    assert_eq!(ns.len(), 3, "번호가 겹치지 않는다");
}

#[tokio::test]
async fn files_a_run_changed_in_its_worktree_are_outputs() {
    let e = env().await;
    let (t, run, _) = room(&e, "명세").await;
    let rs = run.session_id.clone().unwrap();
    let w = e
        .tool(
            "run_workspace",
            json!({"run": run.id, "project": "acme/web", "branch": "docs/spec"}),
            &rs,
        )
        .await
        .unwrap();
    let wt = PathBuf::from(w["worktree"].as_str().unwrap());
    std::fs::create_dir_all(wt.join("out")).unwrap();
    std::fs::write(wt.join("out/spec.html"), "<h1>spec</h1>").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-q", "-m", "spec"]);
    std::fs::write(wt.join("plan.md"), "# plan").unwrap();
    std::fs::write(wt.join("tool.py"), "print(1)").unwrap();
    // 있던 코드를 고친 것은 결과물이 아니다
    std::fs::write(wt.join("app.ts"), "export {}").unwrap();
    std::fs::create_dir_all(wt.join("node_modules/x")).unwrap();
    std::fs::write(wt.join("node_modules/x/readme.md"), "no").unwrap();
    let list = e
        .call("preview.list", json!({"task": format!("#{t}")}))
        .await
        .unwrap();
    let mut names: Vec<&str> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["plan.md", "spec.html", "tool.py"], "{list}");
    assert_eq!(by_name(&list, "tool.py")["kind"], "code");
    assert!(
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["run_id"] == json!(run.id) && p["origin"] == "found")
    );
}

#[tokio::test]
async fn an_output_taken_off_the_list_stays_off_until_it_is_handed_again() {
    let e = env().await;
    let (t, run, chat) = room(&e, "내리기").await;
    let rs = run.session_id.clone().unwrap();
    let task = json!({"task": format!("#{t}")});
    let names = |list: &Value| -> Vec<String> {
        let items = list["items"].as_array().unwrap();
        let mut names: Vec<String> = items
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect();
        names.sort();
        names
    };
    let doc = e.file("verification.md", b"# Check\n");
    let found = e.file("found.md", b"# Found\n");
    wrote(&e, &rs, "Write", &found, true).await;
    let add = json!({"path": doc.to_string_lossy()});
    let first = e.tool("preview_add", add.clone(), &rs).await.unwrap();
    let before = e.call("preview.list", task.clone()).await.unwrap();
    assert_eq!(names(&before), ["found.md", "verification.md"]);

    // 같은 파일을 다시 넘겨도 같은 결과물이고 자리도 그대로다
    let again = e.tool("preview_add", add.clone(), &rs).await.unwrap();
    assert_eq!(again["preview"], first["preview"]);
    let same = e.call("preview.list", task.clone()).await.unwrap();
    let pick = |l: &Value| {
        (
            by_name(l, "verification.md")["seq"].clone(),
            by_name(l, "verification.md")["created_at"].clone(),
        )
    };
    assert_eq!(pick(&same), pick(&before));

    // AI 가 내린다. 파일은 남는다
    let off = json!({"path": doc.to_string_lossy(), "action": "remove"});
    let gone = e.tool("preview_add", off.clone(), &rs).await.unwrap();
    assert_eq!(gone["removed"], true);
    assert!(doc.is_file());
    assert_eq!(
        names(&e.call("preview.list", task.clone()).await.unwrap()),
        ["found.md"]
    );
    assert!(matches!(
        e.tool("preview_add", off, &chat).await,
        Err(AppError::NotFound(_))
    ));

    // 화면에서 내린다. 찾은 파일도 다시 올라오지 않고, 되돌리면 돌아온다
    let id = by_name(&before, "found.md")["id"].clone();
    e.call("preview.hide", json!({"id": id})).await.unwrap();
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(names(&e.call("preview.list", task.clone()).await.unwrap()).is_empty());
    e.call("preview.show", json!({"id": id})).await.unwrap();
    assert_eq!(
        names(&e.call("preview.list", task.clone()).await.unwrap()),
        ["found.md"]
    );

    // 다시 넘기면 올라온다
    e.tool("preview_add", add, &rs).await.unwrap();
    assert_eq!(names(&e.call("preview.list", task).await.unwrap()).len(), 2);
}
