//! 0.1.69(TNG-5521)가 옮긴 자료를 workspace 모양으로 되돌린다 (TNG-5526).

use std::path::Path;

use tting_os_testkit::TestCtx;

/// 0.1.69 가 쓴 모양: 설정의 `projects`, `~/.tting/project/{p}`.
const CONFIG_0_1_69: &str = "projects:\n  - {name: web}\n  - {name: notes}\n";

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

#[tokio::test]
async fn projects_and_folders_go_back_under_the_default_workspace() {
    let t = TestCtx::sqlite(CONFIG_0_1_69).await;
    let paths = t.paths().clone();
    std::fs::create_dir_all(&paths.home).unwrap();
    std::fs::write(paths.config_file(), CONFIG_0_1_69).unwrap();
    let root = paths.legacy_projects_root();
    let main = root.join("web/git/main");
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    std::fs::write(main.join("README.md"), "x").unwrap();
    git(&main, &["add", "."]);
    git(&main, &["commit", "-q", "-m", "init"]);
    let wt = root.join("web").join("git").join("runs").join("a1b2c3d4");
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
    std::fs::create_dir_all(root.join("notes/files")).unwrap();
    std::fs::create_dir_all(root.join(".trash/20261220-old")).unwrap();
    std::fs::create_dir_all(root.join("out")).unwrap();
    std::fs::write(root.join("out/report.pdf"), "pdf").unwrap();

    let (wt_s, root_s) = (
        wt.to_string_lossy().to_string(),
        root.to_string_lossy().to_string(),
    );
    let db = t.ctx.app_sqlite().unwrap();
    db.write(move |tx| {
        tting_os_db::exec(
            tx,
            "INSERT INTO items (id, kind, title, source, source_id, project) VALUES ('T1', 'task', 't', 'manual', 'T1', 'default/web')",
            [],
        )?;
        tting_os_db::exec(
            tx,
            "INSERT INTO chat_sessions (id, kind, claude_session_id, date, cwd, project, started_at, last_at)
             VALUES ('S1', 'run', 'c1', '2026-12-20', ?1, 'default/web', 0, 0),
                    ('S2', 'app', 'c2', '2026-12-20', ?2, NULL, 0, 0)",
            [&wt_s, &root_s],
        )?;
        tting_os_db::exec(
            tx,
            "INSERT INTO runs (id, task_id, session_id, state, project, worktree, started_at, updated_at)
             VALUES ('R1', 'T1', 'S1', 'done', 'default/web', ?1, 0, 0)",
            [&wt_s],
        )
    })
    .await
    .unwrap();
    assert_eq!(
        t.ctx.config().project_refs(),
        ["default/web", "default/notes"],
        "되돌리기 전에도 default workspace 의 project 로 읽는다"
    );

    tting_os_runs::restore_workspaces(&t.ctx).await.unwrap();

    let raw = std::fs::read_to_string(paths.config_file()).unwrap();
    assert!(
        raw.contains("workspaces:") && !raw.contains("\nprojects:"),
        "{raw}"
    );
    assert_eq!(
        t.ctx.config().project_refs(),
        ["default/web", "default/notes"]
    );
    assert!(!root.exists());
    let new_wt = paths.project_run_dir("default", "web", "a1b2c3d4");
    assert_eq!(git(&new_wt, &["symbolic-ref", "--short", "HEAD"]), "run/a1");
    assert!(paths.project_files_dir("default", "notes").is_dir());
    assert!(
        paths
            .workspace_trash_dir("default")
            .join("20261220-old")
            .is_dir()
    );
    assert!(paths.workspaces_root().join("out/report.pdf").is_file());

    let run = tting_os_runs::model::get(db, "R1").await.unwrap();
    assert_eq!(
        run.worktree.as_deref(),
        Some(new_wt.to_string_lossy().as_ref())
    );
    let cwd = |id: &'static str| async move {
        tting_os_chat::store::get(db, id)
            .await
            .unwrap()
            .cwd
            .unwrap()
    };
    assert_eq!(cwd("S1").await, new_wt.to_string_lossy());
    assert_eq!(cwd("S2").await, paths.workspaces_root().to_string_lossy());

    tting_os_runs::restore_workspaces(&t.ctx).await.unwrap();
    assert_eq!(
        t.ctx.config().project_refs(),
        ["default/web", "default/notes"]
    );
}

#[tokio::test]
async fn a_setup_from_before_0_1_69_is_left_alone() {
    let yml = "workspaces:\n  - name: acme\n    projects: []\n";
    let t = TestCtx::sqlite(yml).await;
    std::fs::create_dir_all(&t.paths().home).unwrap();
    std::fs::write(t.paths().config_file(), yml).unwrap();
    tting_os_runs::restore_workspaces(&t.ctx).await.unwrap();
    assert_eq!(
        std::fs::read_to_string(t.paths().config_file()).unwrap(),
        yml
    );
}
