//! project 만들기 · 이름 바꾸기 · 지우기와 Run 이 도는 폴더. git 은 로컬 bare 저장소만 쓴다.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_mcp::{ToolCtx, ToolRegistry};
use tting_task_manager_runs::fake::FakeDriver;
use tting_task_manager_runs::{model, service, service_with};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::TestCtx;

const CONFIG: &str = "workspaces:\n  - name: acme\n    projects: []\n";

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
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
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

struct Env {
    ctx: Arc<Ctx>,
    fake: Arc<FakeDriver>,
    reg: ToolRegistry,
    t: TestCtx,
}

async fn env() -> Env {
    let t = TestCtx::sqlite(CONFIG).await;
    std::fs::create_dir_all(&t.paths().home).unwrap();
    std::fs::write(t.paths().config_file(), CONFIG).unwrap();
    let ctx = t.ctx.clone();
    let fake = Arc::new(FakeDriver::default());
    service_with(&ctx, fake.clone(), Duration::from_millis(200));
    let mut reg = ToolRegistry::new("tting-task-manager", &["app-sessions/app-mcp-tools-runs"]);
    tting_task_manager_runs::tools(ctx.clone(), &mut reg).unwrap();
    Env { ctx, fake, reg, t }
}

async fn rpc(e: &Env, m: &str, a: Value) -> Result<Value, tting_task_manager_base::AppError> {
    tting_task_manager_runs::rpc(e.ctx.clone()).call(m, a).await
}

async fn ok(e: &Env, m: &str, a: Value) -> Value {
    rpc(e, m, a)
        .await
        .unwrap_or_else(|err| panic!("{m}: {err}"))
}

fn project<'a>(list: &'a Value, name: &str) -> &'a Value {
    list["items"][0]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no project {name}"))
}

/// 받기 · 복사가 끝날 때까지 기다린다.
async fn ready(e: &Env, name: &str) -> Value {
    for _ in 0..200 {
        let list = ok(e, "projects.list", json!({})).await;
        let p = project(&list, name).clone();
        if p["state"] != "preparing" {
            return p;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("{name} is still preparing")
}

async fn task(e: &Env, title: &str, project: Option<&str>) -> String {
    let new = tting_task_manager_app::tasks::NewTask {
        title: title.into(),
        workspace: Some("acme".into()),
        project: project.map(String::from),
        ..Default::default()
    };
    tting_task_manager_app::tasks::create(e.ctx.app_sqlite().unwrap(), new)
        .await
        .unwrap()
        .id
}

/// Run 하나를 시작하고 그 Run 과 세션 폴더를 돌려준다.
async fn started(e: &Env, task: &str) -> (model::Run, PathBuf) {
    let n = e.fake.sends.lock().unwrap().len();
    let r = ok(
        e,
        "runs.start",
        json!({"task": format!("#{task}"), "note": format!("일 {n}"), "role": "developer"}),
    )
    .await;
    service(&e.ctx).tick().await.unwrap();
    let db = e.ctx.app_sqlite().unwrap();
    let run = model::get(db, r["id"].as_str().unwrap()).await.unwrap();
    assert_eq!(run.state, "planning", "{:?}", run.last_error);
    let s = tting_task_manager_chat::store::get(db, run.session_id.as_deref().unwrap())
        .await
        .unwrap();
    (run, PathBuf::from(s.cwd.unwrap()))
}

/// 커밋 하나가 든 로컬 bare 저장소.
fn bare_repo(root: &Path) -> PathBuf {
    let (seed, bare) = (root.join("seed"), root.join("origin.git"));
    std::fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    std::fs::write(seed.join("README.md"), "hello").unwrap();
    git(&seed, &["add", "."]);
    git(&seed, &["commit", "-q", "-m", "init"]);
    git(
        root,
        &[
            "clone",
            "-q",
            "--bare",
            seed.to_str().unwrap(),
            bare.to_str().unwrap(),
        ],
    );
    bare
}

#[tokio::test]
async fn an_empty_project_runs_in_its_files_folder_and_a_task_without_one_in_the_workspace_root() {
    let e = env().await;
    let made = ok(
        &e,
        "projects.create",
        json!({"workspace": "acme", "name": "광고 정산", "source": "empty"}),
    )
    .await;
    assert_eq!(made["ref"], "acme/광고 정산");
    assert_eq!(made["state"], "ready");
    let files = e.t.paths().project_files_dir("acme", "광고 정산");
    assert!(files.is_dir());
    let raw = std::fs::read_to_string(e.t.paths().config_file()).unwrap();
    assert!(
        raw.contains("name: 광고 정산") && !raw.contains("tting:"),
        "{raw}"
    );

    let t = task(&e, "정산 보고서", Some("acme/광고 정산")).await;
    let place = ok(&e, "runs.place", json!({"task": format!("#{t}")})).await;
    assert_eq!(place["kind"], "files");
    assert_eq!(place["path"], files.to_string_lossy().as_ref());
    assert!(place["branch"].is_null());
    let (run, cwd) = started(&e, &t).await;
    assert_eq!(cwd, files);
    assert_eq!(run.project.as_deref(), Some("acme/광고 정산"));
    assert!(run.worktree.is_none() && run.branch.is_none());
    let sent = e.fake.sends.lock().unwrap().last().unwrap().1.clone();
    assert!(
        sent.contains(&format!("Working folder: {}", files.display())),
        "{sent}"
    );
    assert!(!sent.contains("Branch:"));

    let free = task(&e, "프로젝트 없는 일", None).await;
    assert_eq!(
        ok(&e, "runs.place", json!({"task": format!("#{free}")})).await["kind"],
        "home"
    );
    assert_eq!(started(&e, &free).await.1, e.t.paths().workspaces_root());

    let dup = rpc(
        &e,
        "projects.create",
        json!({"workspace": "acme", "name": "광고 정산", "source": "empty"}),
    )
    .await
    .unwrap_err();
    assert_eq!(dup.key(), Some("server.error.project_exists"));
    let bad = rpc(
        &e,
        "projects.create",
        json!({"workspace": "acme", "name": "a/b", "source": "empty"}),
    )
    .await
    .unwrap_err();
    assert_eq!(bad.key(), Some("server.error.invalid_name"));
}

#[tokio::test]
async fn a_git_project_is_cloned_and_each_run_gets_its_own_worktree_and_branch() {
    let e = env().await;
    let outside = tempfile::tempdir().unwrap();
    let bare = bare_repo(outside.path());
    let made = ok(
        &e,
        "projects.create",
        json!({"workspace": "acme", "name": "web", "source": "git", "url": bare.to_string_lossy()}),
    )
    .await;
    assert_eq!(made["state"], "preparing");
    let p = ready(&e, "web").await;
    assert_eq!(p["state"], "ready", "{p}");
    assert_eq!(p["kind"], "git");
    let main = e.t.paths().project_git_main("acme", "web");
    assert_eq!(
        std::fs::read_to_string(main.join("README.md")).unwrap(),
        "hello"
    );

    let t = task(&e, "로그인 고치기", Some("acme/web")).await;
    let place = ok(&e, "runs.place", json!({"task": format!("#{t}")})).await;
    assert_eq!(place["kind"], "git");
    assert_eq!(place["branch"], "main");
    assert_eq!(
        place["path"],
        main.parent().unwrap().to_string_lossy().as_ref()
    );

    let (run, cwd) = started(&e, &t).await;
    assert!(
        cwd.starts_with(main.parent().unwrap().join("runs")),
        "{}",
        cwd.display()
    );
    assert_eq!(
        run.worktree.as_deref(),
        Some(cwd.to_string_lossy().as_ref())
    );
    let first = run.branch.clone().unwrap();
    assert!(first.starts_with("run/"));
    assert_eq!(git(&cwd, &["symbolic-ref", "--short", "HEAD"]), first);
    assert_eq!(
        std::fs::read_to_string(cwd.join("README.md")).unwrap(),
        "hello"
    );
    let sent = e.fake.sends.lock().unwrap().last().unwrap().1.clone();
    assert!(sent.contains(&format!("Branch: {first}")), "{sent}");

    // 에이전트가 이름을 정하면 그 worktree 의 브랜치 이름이 바뀐다
    let tc = ToolCtx {
        session_id: run.session_id.clone(),
        ..Default::default()
    };
    let plan = json!({"run": run.id, "kind": "code", "estimate_minutes": 10, "plan": "1. 고친다"});
    e.reg.call("run_plan", plan, tc.clone()).await.unwrap();
    let w = e
        .reg
        .call(
            "run_workspace",
            json!({"run": run.id, "project": "acme/web", "branch": "fix/login"}),
            tc,
        )
        .await
        .unwrap()
        .result;
    assert_eq!(w["worktree"], cwd.to_string_lossy().as_ref());
    assert_eq!(w["branch"], "fix/login");
    assert_eq!(git(&cwd, &["symbolic-ref", "--short", "HEAD"]), "fix/login");
    assert_eq!(
        model::get(e.ctx.app_sqlite().unwrap(), &run.id)
            .await
            .unwrap()
            .branch
            .as_deref(),
        Some("fix/login")
    );

    // 같은 할 일의 두 번째 Run 은 다른 폴더 · 다른 브랜치
    let (second, cwd2) = started(&e, &t).await;
    assert_ne!(cwd2, cwd);
    assert_ne!(second.branch, Some("fix/login".into()));

    let busy = rpc(
        &e,
        "projects.rename",
        json!({"project": "acme/web", "name": "site"}),
    )
    .await
    .unwrap_err();
    assert_eq!(busy.key(), Some("server.error.project_busy"));
}

#[tokio::test]
async fn a_folder_on_this_computer_is_copied_and_a_git_folder_is_cloned() {
    let e = env().await;
    let outside = tempfile::tempdir().unwrap();
    let plain = outside.path().join("plain");
    std::fs::create_dir_all(plain.join("docs")).unwrap();
    std::fs::write(plain.join("docs/spec.md"), "spec").unwrap();
    ok(&e, "projects.create", json!({"workspace": "acme", "name": "spec", "source": "folder", "path": plain.to_string_lossy()})).await;
    let p = ready(&e, "spec").await;
    assert_eq!(
        (p["state"].as_str(), p["kind"].as_str()),
        (Some("ready"), Some("files")),
        "{p}"
    );
    let copy =
        e.t.paths()
            .project_files_dir("acme", "spec")
            .join("docs/spec.md");
    assert_eq!(std::fs::read_to_string(copy).unwrap(), "spec");
    assert!(plain.join("docs/spec.md").is_file(), "원본은 그대로");

    let code = outside.path().join("code");
    std::fs::create_dir_all(&code).unwrap();
    git(&code, &["init", "-q", "-b", "trunk"]);
    std::fs::write(code.join("main.rs"), "fn main() {}").unwrap();
    git(&code, &["add", "."]);
    git(&code, &["commit", "-q", "-m", "init"]);
    ok(&e, "projects.create", json!({"workspace": "acme", "name": "code", "source": "folder", "path": code.to_string_lossy()})).await;
    let p = ready(&e, "code").await;
    assert_eq!(
        (p["state"].as_str(), p["kind"].as_str()),
        (Some("ready"), Some("git")),
        "{p}"
    );
    let main = e.t.paths().project_git_main("acme", "code");
    assert!(main.join("main.rs").is_file());
    assert!(git(&main, &["remote", "get-url", "origin"]).ends_with("code"));
    let t = task(&e, "코드 일", Some("acme/code")).await;
    assert_eq!(
        ok(&e, "runs.place", json!({"task": format!("#{t}")})).await["branch"],
        "trunk"
    );

    let missing = rpc(
        &e,
        "projects.create",
        json!({"workspace": "acme", "name": "x", "source": "folder", "path": "/nope/never"}),
    )
    .await
    .unwrap_err();
    assert_eq!(missing.key(), Some("server.error.project_folder_missing"));
    let fail = ok(&e, "projects.create", json!({"workspace": "acme", "name": "gone", "source": "git", "url": outside.path().join("no.git").to_string_lossy()})).await;
    assert_eq!(fail["state"], "preparing");
    let p = ready(&e, "gone").await;
    assert_eq!(p["state"], "failed");
    assert!(p["error"].as_str().is_some_and(|s| !s.is_empty()));
}

#[tokio::test]
async fn renaming_carries_tasks_and_the_folder_and_deleting_moves_the_folder_to_the_trash() {
    let e = env().await;
    ok(
        &e,
        "projects.create",
        json!({"workspace": "acme", "name": "docs", "source": "empty"}),
    )
    .await;
    let files = e.t.paths().project_files_dir("acme", "docs");
    std::fs::write(files.join("note.md"), "n").unwrap();
    let t = task(&e, "문서 일", Some("acme/docs")).await;
    let app = tting_task_manager_app::rpc(e.ctx.clone());
    let tree = app
        .call("folders.tree", json!({"workspace": "acme"}))
        .await
        .unwrap();
    let folder = tree["folders"][0]["id"].as_str().unwrap().to_string();
    let sub = app
        .call(
            "folders.create",
            json!({"workspace": "acme", "parent_id": folder, "name": "초안"}),
        )
        .await
        .unwrap();

    let r = ok(
        &e,
        "projects.rename",
        json!({"project": "acme/docs", "name": "문서"}),
    )
    .await;
    assert_eq!(r["ref"], "acme/문서");
    assert_eq!(r["tasks"], 1);
    assert!(!files.exists());
    assert!(
        e.t.paths()
            .project_files_dir("acme", "문서")
            .join("note.md")
            .is_file()
    );
    let db = e.ctx.app_sqlite().unwrap();
    assert_eq!(
        tting_task_manager_app::tasks::get(db, &t)
            .await
            .unwrap()
            .project
            .as_deref(),
        Some("acme/문서")
    );
    let tree = app
        .call("folders.tree", json!({"workspace": "acme"}))
        .await
        .unwrap();
    let rows = tree["folders"].as_array().unwrap();
    assert_eq!(
        rows.len(),
        2,
        "project 폴더는 새로 생기지 않고 이름만 바뀐다"
    );
    let top = rows.iter().find(|f| f["kind"] == "project").unwrap();
    assert_eq!(
        (
            top["id"].as_str(),
            top["name"].as_str(),
            top["project"].as_str()
        ),
        (Some(folder.as_str()), Some("문서"), Some("acme/문서"))
    );
    assert_eq!(
        rows.iter().find(|f| f["id"] == sub["id"]).unwrap()["project"],
        "acme/문서"
    );

    let d = ok(&e, "projects.delete", json!({"project": "acme/문서"})).await;
    assert_eq!(d["tasks"], 1);
    let trash = PathBuf::from(d["trash"].as_str().unwrap());
    assert!(trash.starts_with(e.t.paths().workspace_trash_dir("acme")));
    assert!(
        trash.join("files/note.md").is_file(),
        "작업 폴더는 지우지 않고 옮긴다"
    );
    assert!(
        std::fs::read_to_string(trash.join(".deleted.json"))
            .unwrap()
            .contains("acme/문서")
    );
    assert!(!e.t.paths().project_dir("acme", "문서").exists());
    assert!(
        tting_task_manager_app::tasks::get(db, &t)
            .await
            .unwrap()
            .project
            .is_none()
    );
    assert!(
        ok(&e, "projects.list", json!({})).await["items"][0]["projects"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let gone = rpc(&e, "projects.delete", json!({"project": "acme/문서"}))
        .await
        .unwrap_err();
    assert_eq!(gone.key(), Some("server.error.project_not_configured"));
}

async fn info(e: &Env) -> Value {
    ok(e, "workspaces.info", json!({})).await
}

#[tokio::test]
async fn a_workspace_is_made_renamed_with_everything_in_it_and_deleted_only_when_empty() {
    let e = env().await;
    let db = e.ctx.app_sqlite().unwrap();
    ok(
        &e,
        "projects.create",
        json!({"workspace": "acme", "name": "docs", "source": "empty"}),
    )
    .await;
    std::fs::write(
        e.t.paths()
            .project_files_dir("acme", "docs")
            .join("note.md"),
        "n",
    )
    .unwrap();
    let t = task(&e, "문서 일", Some("acme/docs")).await;
    let app = tting_task_manager_app::rpc(e.ctx.clone());
    let tree = app
        .call("folders.tree", json!({"workspace": "acme"}))
        .await
        .unwrap();
    let made = app
        .call(
            "folders.create",
            json!({"workspace": "acme", "parent_id": tree["folders"][0]["id"], "name": "초안"}),
        )
        .await
        .unwrap();
    app.call(
        "folders.place",
        json!({"ref": format!("#{t}"), "folder_id": made["id"]}),
    )
    .await
    .unwrap();
    let chat = tting_task_manager_chat::create_room(&e.ctx, None, None, Some("잡담"), Some("acme"))
        .await
        .unwrap();

    let chats = tting_task_manager_chat::rpc(e.ctx.clone());
    let topic = json!({"title": "가을 행사", "workspace": "acme"});
    chats.call("chat.save_topic", topic).await.unwrap();

    ok(&e, "workspaces.create", json!({"name": "개인"})).await;
    let before = info(&e).await;
    assert_eq!(before["items"].as_array().unwrap().len(), 2);
    assert_eq!(
        (
            before["items"][0]["tasks"].as_i64(),
            before["items"][0]["projects"].as_i64(),
            before["items"][0]["empty"].as_bool()
        ),
        (Some(1), Some(1), Some(false))
    );
    assert_eq!(before["items"][1]["empty"], true);
    assert!(e.t.paths().workspace_dir("개인").is_dir());
    assert_eq!(
        rpc(&e, "workspaces.create", json!({"name": "acme"}))
            .await
            .unwrap_err()
            .key(),
        Some("server.error.workspace_exists")
    );
    assert_eq!(
        rpc(&e, "workspaces.create", json!({"name": "a/b"}))
            .await
            .unwrap_err()
            .key(),
        Some("server.error.invalid_name")
    );
    assert_eq!(
        rpc(&e, "workspaces.delete", json!({"name": "acme"}))
            .await
            .unwrap_err()
            .key(),
        Some("server.error.workspace_not_empty")
    );

    // 도는 Run 이 있으면 이름을 못 바꾼다
    let (run, _) = started(&e, &t).await;
    assert_eq!(
        rpc(
            &e,
            "workspaces.rename",
            json!({"name": "acme", "to": "우리 팀"})
        )
        .await
        .unwrap_err()
        .key(),
        Some("server.error.workspace_busy")
    );
    service(&e.ctx).stop(&run.id).await.unwrap();

    let r = ok(
        &e,
        "workspaces.rename",
        json!({"name": "acme", "to": "우리 팀"}),
    )
    .await;
    assert_eq!(r["name"], "우리 팀");
    assert!(!e.t.paths().workspace_dir("acme").exists());
    assert!(
        e.t.paths()
            .project_files_dir("우리 팀", "docs")
            .join("note.md")
            .is_file()
    );
    let item = tting_task_manager_app::tasks::get(db, &t).await.unwrap();
    assert_eq!(
        (item.workspace.as_str(), item.project.as_deref()),
        ("우리 팀", Some("우리 팀/docs"))
    );
    let tree = app
        .call("folders.tree", json!({"workspace": "우리 팀"}))
        .await
        .unwrap();
    assert_eq!(tree["folders"].as_array().unwrap().len(), 2);
    assert!(
        tree["folders"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["project"] == "우리 팀/docs")
    );
    assert_eq!(tree["links"].as_array().unwrap().len(), 1);
    assert!(
        app.call("folders.tree", json!({"workspace": "acme"}))
            .await
            .unwrap()["folders"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        tting_task_manager_chat::store::get(db, &chat.id)
            .await
            .unwrap()
            .workspace
            .as_deref(),
        Some("우리 팀")
    );
    let topics = chats
        .call("chat.topics", json!({"workspace": "우리 팀"}))
        .await
        .unwrap();
    assert_eq!(topics["items"][0]["title"], "가을 행사");
    let after = model::get(db, &run.id).await.unwrap();
    assert_eq!(after.project.as_deref(), Some("우리 팀/docs"));
    let cwd = tting_task_manager_chat::store::get(db, after.session_id.as_deref().unwrap())
        .await
        .unwrap()
        .cwd
        .unwrap();
    assert_eq!(
        PathBuf::from(cwd),
        e.t.paths().project_files_dir("우리 팀", "docs")
    );
    let raw = std::fs::read_to_string(e.t.paths().config_file()).unwrap();
    assert!(
        raw.contains("name: 우리 팀") && !raw.contains("name: acme"),
        "{raw}"
    );
    assert_eq!(info(&e).await["default"], "우리 팀");

    ok(&e, "workspaces.delete", json!({"name": "개인"})).await;
    assert!(!e.t.paths().workspace_dir("개인").exists());
    let last = info(&e).await;
    assert_eq!(last["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        last["items"][0]["empty"], false,
        "마지막 하나는 지울 수 없다"
    );
}

#[tokio::test]
async fn the_unnamed_default_workspace_keeps_its_tasks_when_another_is_made_or_it_is_renamed() {
    let t = TestCtx::sqlite("").await;
    std::fs::create_dir_all(&t.paths().home).unwrap();
    let e = Env {
        ctx: t.ctx.clone(),
        fake: Arc::new(FakeDriver::default()),
        reg: ToolRegistry::new("tting-task-manager", &[]),
        t,
    };
    let db = e.ctx.app_sqlite().unwrap();
    let id = tting_task_manager_app::tasks::create(
        db,
        tting_task_manager_app::tasks::NewTask {
            title: "첫 일".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .id;
    assert_eq!(info(&e).await["items"][0]["name"], "default");

    ok(&e, "workspaces.create", json!({"name": "side"})).await;
    let names: Vec<String> = info(&e).await["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        names,
        ["default", "side"],
        "이름 없이 쓰던 default 를 목록에 남긴다"
    );
    assert_eq!(info(&e).await["items"][0]["tasks"], 1);

    ok(
        &e,
        "workspaces.rename",
        json!({"name": "default", "to": "main"}),
    )
    .await;
    assert_eq!(
        tting_task_manager_app::tasks::get(db, &id)
            .await
            .unwrap()
            .workspace,
        "main"
    );
    assert_eq!(e.ctx.config().default_workspace(), "main");
    let _ = &e.fake;
    let _ = &e.reg;
}
