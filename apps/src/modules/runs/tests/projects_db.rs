//! project 만들기 · 이름 바꾸기 · 지우기와 Run 이 도는 폴더. git 은 로컬 bare 저장소만 쓴다.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tting_os_mcp::{ToolCtx, ToolRegistry};
use tting_os_runs::fake::FakeDriver;
use tting_os_runs::{model, service, service_with};
use tting_os_runtime::Ctx;
use tting_os_testkit::TestCtx;

const CONFIG: &str = "projects: []\n";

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
    let mut reg = ToolRegistry::new("tting-os", &["app-sessions/app-mcp-tools-runs"]);
    tting_os_runs::tools(ctx.clone(), &mut reg).unwrap();
    Env { ctx, fake, reg, t }
}

async fn rpc(e: &Env, m: &str, a: Value) -> Result<Value, tting_os_base::AppError> {
    tting_os_runs::rpc(e.ctx.clone()).call(m, a).await
}

async fn ok(e: &Env, m: &str, a: Value) -> Value {
    rpc(e, m, a)
        .await
        .unwrap_or_else(|err| panic!("{m}: {err}"))
}

fn project<'a>(list: &'a Value, name: &str) -> &'a Value {
    list["items"]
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
    let new = tting_os_app::tasks::NewTask {
        title: title.into(),
        project: project.map(String::from),
        ..Default::default()
    };
    tting_os_app::tasks::create(e.ctx.app_sqlite().unwrap(), new)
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
    let s = tting_os_chat::store::get(db, run.session_id.as_deref().unwrap())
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
async fn an_empty_project_runs_in_its_files_folder_and_a_task_without_one_in_the_project_root() {
    let e = env().await;
    let made = ok(
        &e,
        "projects.create",
        json!({"name": "광고 정산", "source": "empty"}),
    )
    .await;
    assert_eq!(made["name"], "광고 정산");
    assert_eq!(made["state"], "ready");
    let files = e.t.paths().project_files_dir("광고 정산");
    assert!(files.is_dir());
    let raw = std::fs::read_to_string(e.t.paths().config_file()).unwrap();
    assert!(
        raw.contains("name: 광고 정산") && !raw.contains("tting:"),
        "{raw}"
    );

    let t = task(&e, "정산 보고서", Some("광고 정산")).await;
    let place = ok(&e, "runs.place", json!({"task": format!("#{t}")})).await;
    assert_eq!(place["kind"], "files");
    assert_eq!(place["path"], files.to_string_lossy().as_ref());
    assert!(place["branch"].is_null());
    let (run, cwd) = started(&e, &t).await;
    assert_eq!(cwd, files);
    assert_eq!(run.project.as_deref(), Some("광고 정산"));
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
    assert_eq!(started(&e, &free).await.1, e.t.paths().projects_root());

    let dup = rpc(
        &e,
        "projects.create",
        json!({"name": "광고 정산", "source": "empty"}),
    )
    .await
    .unwrap_err();
    assert_eq!(dup.key(), Some("server.error.project_exists"));
    let bad = rpc(
        &e,
        "projects.create",
        json!({"name": "a/b", "source": "empty"}),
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
        json!({"name": "web", "source": "git", "url": bare.to_string_lossy()}),
    )
    .await;
    assert_eq!(made["state"], "preparing");
    let p = ready(&e, "web").await;
    assert_eq!(p["state"], "ready", "{p}");
    assert_eq!(p["kind"], "git");
    let main = e.t.paths().project_git_main("web");
    assert_eq!(
        std::fs::read_to_string(main.join("README.md")).unwrap(),
        "hello"
    );

    let t = task(&e, "로그인 고치기", Some("web")).await;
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
            json!({"run": run.id, "project": "web", "branch": "fix/login"}),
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
        json!({"project": "web", "name": "site"}),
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
    ok(
        &e,
        "projects.create",
        json!({"name": "spec", "source": "folder", "path": plain.to_string_lossy()}),
    )
    .await;
    let p = ready(&e, "spec").await;
    assert_eq!(
        (p["state"].as_str(), p["kind"].as_str()),
        (Some("ready"), Some("files")),
        "{p}"
    );
    let copy = e.t.paths().project_files_dir("spec").join("docs/spec.md");
    assert_eq!(std::fs::read_to_string(copy).unwrap(), "spec");
    assert!(plain.join("docs/spec.md").is_file(), "원본은 그대로");

    let code = outside.path().join("code");
    std::fs::create_dir_all(&code).unwrap();
    git(&code, &["init", "-q", "-b", "trunk"]);
    std::fs::write(code.join("main.rs"), "fn main() {}").unwrap();
    git(&code, &["add", "."]);
    git(&code, &["commit", "-q", "-m", "init"]);
    ok(
        &e,
        "projects.create",
        json!({"name": "code", "source": "folder", "path": code.to_string_lossy()}),
    )
    .await;
    let p = ready(&e, "code").await;
    assert_eq!(
        (p["state"].as_str(), p["kind"].as_str()),
        (Some("ready"), Some("git")),
        "{p}"
    );
    let main = e.t.paths().project_git_main("code");
    assert!(main.join("main.rs").is_file());
    assert!(git(&main, &["remote", "get-url", "origin"]).ends_with("code"));
    let t = task(&e, "코드 일", Some("code")).await;
    assert_eq!(
        ok(&e, "runs.place", json!({"task": format!("#{t}")})).await["branch"],
        "trunk"
    );

    let missing = rpc(
        &e,
        "projects.create",
        json!({"name": "x", "source": "folder", "path": "/nope/never"}),
    )
    .await
    .unwrap_err();
    assert_eq!(missing.key(), Some("server.error.project_folder_missing"));
    let fail = ok(&e, "projects.create", json!({"name": "gone", "source": "git", "url": outside.path().join("no.git").to_string_lossy()})).await;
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
        json!({"name": "docs", "source": "empty"}),
    )
    .await;
    let files = e.t.paths().project_files_dir("docs");
    std::fs::write(files.join("note.md"), "n").unwrap();
    let t = task(&e, "문서 일", Some("docs")).await;
    let app = tting_os_app::rpc(e.ctx.clone());
    let tree = app.call("folders.tree", json!({})).await.unwrap();
    let folder = tree["folders"][0]["id"].as_str().unwrap().to_string();
    let sub = app
        .call(
            "folders.create",
            json!({"parent_id": folder, "name": "초안"}),
        )
        .await
        .unwrap();

    let r = ok(
        &e,
        "projects.rename",
        json!({"project": "docs", "name": "문서"}),
    )
    .await;
    assert_eq!(r["name"], "문서");
    assert_eq!(r["tasks"], 1);
    assert!(!files.exists());
    assert!(
        e.t.paths()
            .project_files_dir("문서")
            .join("note.md")
            .is_file()
    );
    let db = e.ctx.app_sqlite().unwrap();
    assert_eq!(
        tting_os_app::tasks::get(db, &t)
            .await
            .unwrap()
            .project
            .as_deref(),
        Some("문서")
    );
    let tree = app.call("folders.tree", json!({})).await.unwrap();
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
        (Some(folder.as_str()), Some("문서"), Some("문서"))
    );
    assert_eq!(
        rows.iter().find(|f| f["id"] == sub["id"]).unwrap()["project"],
        "문서"
    );

    let d = ok(&e, "projects.delete", json!({"project": "문서"})).await;
    assert_eq!(d["tasks"], 1);
    let trash = PathBuf::from(d["trash"].as_str().unwrap());
    assert!(trash.starts_with(e.t.paths().project_trash_dir()));
    assert!(
        trash.join("files/note.md").is_file(),
        "작업 폴더는 지우지 않고 옮긴다"
    );
    assert!(
        std::fs::read_to_string(trash.join(".deleted.json"))
            .unwrap()
            .contains("문서")
    );
    assert!(!e.t.paths().project_dir("문서").exists());
    assert!(
        tting_os_app::tasks::get(db, &t)
            .await
            .unwrap()
            .project
            .is_none()
    );
    assert!(
        ok(&e, "projects.list", json!({})).await["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let gone = rpc(&e, "projects.delete", json!({"project": "문서"}))
        .await
        .unwrap_err();
    assert_eq!(gone.key(), Some("server.error.project_not_configured"));
}

/// TNG-5521 이전 모양: 설정의 `workspaces`, `~/.tting/workspace/{ws}/project/{p}`, 자료의 `'{ws}/{p}'`.
const OLD_CONFIG: &str = "workspaces:
  - name: acme
    projects:
      - {name: web}
      - {name: docs}
  - name: home
    projects:
      - {name: web}
";

async fn old_env(root: &Path) -> Env {
    let t = TestCtx::sqlite(OLD_CONFIG).await;
    std::fs::create_dir_all(&t.paths().home).unwrap();
    std::fs::write(t.paths().config_file(), OLD_CONFIG).unwrap();
    let old = t.paths().legacy_workspaces_root();
    // acme/web 은 git 과 Run worktree 하나, home/web 은 git 없는 파일, 옛 뿌리엔 project 없는 Run 이 남긴 폴더
    let main = old.join("acme/project/web/git/main");
    std::fs::create_dir_all(main.parent().unwrap()).unwrap();
    let bare = bare_repo(root);
    git(
        root,
        &[
            "clone",
            "-q",
            bare.to_str().unwrap(),
            main.to_str().unwrap(),
        ],
    );
    let wt = old.join("acme/project/web/git/runs/a1b2c3d4");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "run/a1",
            wt.to_str().unwrap(),
        ],
    );
    std::fs::create_dir_all(old.join("home/project/web/files")).unwrap();
    std::fs::write(old.join("home/project/web/files/note.md"), "n").unwrap();
    std::fs::create_dir_all(old.join("acme/.trash/20261201T000000-old")).unwrap();
    std::fs::create_dir_all(old.join("out")).unwrap();
    std::fs::write(old.join("out/report.pdf"), "pdf").unwrap();

    let (wt_s, old_s) = (
        wt.to_string_lossy().to_string(),
        old.to_string_lossy().to_string(),
    );
    t.ctx
        .app_sqlite()
        .unwrap()
        .write(move |tx| {
            for (id, project) in [("T1", "acme/web"), ("T2", "home/web"), ("T3", "acme/gone")] {
                tting_os_db::exec(
                    tx,
                    "INSERT INTO items (id, kind, title, source, source_id, project) VALUES (?1, 'task', ?1, 'manual', ?1, ?2)",
                    [id, project],
                )?;
            }
            tting_os_db::exec(
                tx,
                "INSERT INTO chat_sessions (id, kind, claude_session_id, date, cwd, project, started_at, last_at)
                 VALUES ('S1', 'run', 'c1', '2026-12-15', ?1, 'acme/web', 0, 0),
                        ('S2', 'app', 'c2', '2026-12-15', ?2, NULL, 0, 0)",
                [&wt_s, &old_s],
            )?;
            tting_os_db::exec(
                tx,
                "INSERT INTO runs (id, task_id, session_id, state, project, worktree, started_at, updated_at)
                 VALUES ('R1', 'T1', 'S1', 'done', 'acme/web', ?1, 0, 0)",
                [&wt_s],
            )?;
            tting_os_db::exec(
                tx,
                "INSERT INTO window_folders (id, project, kind, name) VALUES ('F1', 'home/web', 'project', 'web')",
                [],
            )
        })
        .await
        .unwrap();
    let ctx = t.ctx.clone();
    Env {
        ctx,
        fake: Arc::new(FakeDriver::default()),
        reg: ToolRegistry::new("tting-os", &[]),
        t,
    }
}

#[tokio::test]
async fn old_workspaces_fold_into_one_project_list_with_their_folders_and_tasks() {
    let root = tempfile::tempdir().unwrap();
    let e = old_env(root.path()).await;
    let paths = e.t.paths();
    assert_eq!(
        e.ctx.config().project_names(),
        ["web", "docs", "web-home"],
        "옮기기 전에도 한 목록으로 읽는다"
    );

    tting_os_runs::fold_workspaces(&e.ctx).await.unwrap();

    let raw = std::fs::read_to_string(paths.config_file()).unwrap();
    assert!(!raw.contains("workspaces"), "{raw}");
    assert_eq!(e.ctx.config().project_names(), ["web", "docs", "web-home"]);
    assert!(!paths.legacy_workspaces_root().exists());
    let wt = paths.project_run_dir("web", "a1b2c3d4");
    assert_eq!(
        git(&wt, &["symbolic-ref", "--short", "HEAD"]),
        "run/a1",
        "옮긴 worktree 가 git/main 과 다시 이어진다"
    );
    assert!(git(&paths.project_git_main("web"), &["worktree", "list"]).contains("a1b2c3d4"));
    assert!(
        paths
            .project_files_dir("web-home")
            .join("note.md")
            .is_file()
    );
    assert!(
        paths
            .project_trash_dir()
            .join("20261201T000000-old")
            .is_dir()
    );
    assert!(paths.projects_root().join("out/report.pdf").is_file());

    let db = e.ctx.app_sqlite().unwrap();
    let project =
        |id: &'static str| async move { tting_os_app::tasks::get(db, id).await.unwrap().project };
    assert_eq!(project("T1").await.as_deref(), Some("web"));
    assert_eq!(project("T2").await.as_deref(), Some("web-home"));
    assert_eq!(project("T3").await.as_deref(), Some("gone"));
    let run = model::get(db, "R1").await.unwrap();
    assert_eq!(run.project.as_deref(), Some("web"));
    assert_eq!(run.worktree.as_deref(), Some(wt.to_string_lossy().as_ref()));
    let cwd = |id: &'static str| async move {
        tting_os_chat::store::get(db, id)
            .await
            .unwrap()
            .cwd
            .unwrap()
    };
    assert_eq!(cwd("S1").await, wt.to_string_lossy());
    assert_eq!(cwd("S2").await, paths.projects_root().to_string_lossy());
    let folder: String = db
        .read(|c| tting_os_db::scalar(c, "SELECT project FROM window_folders WHERE id = 'F1'", []))
        .await
        .unwrap();
    assert_eq!(folder, "web-home");

    // 한 번 더 불러도 바뀌는 것이 없다
    tting_os_runs::fold_workspaces(&e.ctx).await.unwrap();
    assert_eq!(project("T2").await.as_deref(), Some("web-home"));
    assert_eq!(e.ctx.config().project_names(), ["web", "docs", "web-home"]);
    let _ = (&e.fake, &e.reg);
}

#[tokio::test]
async fn a_setup_without_old_workspaces_is_left_alone() {
    let e = env().await;
    let before = std::fs::read_to_string(e.t.paths().config_file()).unwrap();
    tting_os_runs::fold_workspaces(&e.ctx).await.unwrap();
    assert_eq!(
        std::fs::read_to_string(e.t.paths().config_file()).unwrap(),
        before
    );
    assert!(!e.t.paths().legacy_workspaces_root().exists());
}
