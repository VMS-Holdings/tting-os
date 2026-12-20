//! Explorer 의 폴더 내주기 · 거두기와 목록. 내주지 않은 폴더와 그 밖으로 나가는 경로는 읽지 못한다.

use std::path::Path;

use serde_json::{Value, json};
use tting_os_base::AppError;
use tting_os_testkit::TestCtx;

const CONFIG: &str = "workspaces:\n  - name: acme\n    projects: []\n";

async fn env() -> TestCtx {
    let t = TestCtx::sqlite(CONFIG).await;
    std::fs::create_dir_all(&t.paths().home).unwrap();
    std::fs::write(t.paths().config_file(), CONFIG).unwrap();
    t
}

async fn rpc(t: &TestCtx, m: &str, a: Value) -> Result<Value, AppError> {
    tting_os_runs::rpc(t.ctx.clone()).call(m, a).await
}

fn tree(root: &Path) {
    std::fs::create_dir_all(root.join("src/billing")).unwrap();
    std::fs::write(root.join("README.md"), "hello").unwrap();
    std::fs::write(root.join(".env"), "x").unwrap();
    std::fs::write(root.join("src/app.ts"), "export {}").unwrap();
}

fn names(v: &Value) -> Vec<String> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn grant_lists_folders_first_and_revoke_closes_the_folder() {
    let t = env().await;
    let outside = tempfile::tempdir().unwrap();
    tree(outside.path());
    let path = outside.path().to_string_lossy().to_string();

    // 바탕화면 폴더는 내주지 않아도 늘 첫 줄에 있다
    let first = rpc(&t, "disk.roots", json!({})).await.unwrap();
    assert_eq!(first["items"].as_array().unwrap().len(), 1);
    assert_eq!(first["items"][0]["builtin"], true);
    let root = rpc(&t, "disk.grant", json!({"path": path})).await.unwrap();
    let root_path = root["path"].as_str().unwrap().to_string();
    // 같은 폴더를 다시 내줘도 한 줄이다
    rpc(&t, "disk.grant", json!({"path": path})).await.unwrap();
    let roots = rpc(&t, "disk.roots", json!({})).await.unwrap();
    assert_eq!(roots["items"].as_array().unwrap().len(), 2);
    assert_eq!(roots["items"][1]["exists"], true);
    assert_eq!(roots["items"][1]["builtin"], false);

    let top = rpc(&t, "disk.list", json!({"root": root_path}))
        .await
        .unwrap();
    assert_eq!(names(&top), ["src", ".env", "README.md"]);
    assert_eq!(top["items"][0]["kind"], "dir");
    assert_eq!(top["items"][1]["hidden"], true);
    assert_eq!(top["items"][2]["size"], 5);

    let sub = rpc(&t, "disk.list", json!({"root": root_path, "dir": "src"}))
        .await
        .unwrap();
    assert_eq!(names(&sub), ["billing", "app.ts"]);
    assert_eq!(sub["dir"], "src");

    rpc(&t, "disk.revoke", json!({"path": root_path}))
        .await
        .unwrap();
    let closed = rpc(&t, "disk.list", json!({"root": root_path}))
        .await
        .unwrap_err();
    assert_eq!(closed.key(), Some("server.error.disk_not_allowed"));
}

#[tokio::test]
async fn paths_that_leave_the_folder_are_refused() {
    let t = env().await;
    let outside = tempfile::tempdir().unwrap();
    let shared = outside.path().join("shared");
    let secret = outside.path().join("secret");
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::create_dir_all(&secret).unwrap();
    let root = rpc(&t, "disk.grant", json!({"path": shared.to_string_lossy()}))
        .await
        .unwrap();
    let root_path = root["path"].as_str().unwrap().to_string();

    let up = rpc(
        &t,
        "disk.list",
        json!({"root": root_path, "dir": "../secret"}),
    )
    .await
    .unwrap_err();
    assert_eq!(up.key(), Some("server.error.disk_not_allowed"));

    let other = rpc(&t, "disk.list", json!({"root": secret.to_string_lossy()}))
        .await
        .unwrap_err();
    assert_eq!(other.key(), Some("server.error.disk_not_allowed"));
}

#[cfg(unix)] // cfg-allow: 폴더 링크를 권한 없이 만들 수 있는 곳이 Unix 뿐이다
#[tokio::test]
async fn a_link_that_points_outside_is_not_followed() {
    let t = env().await;
    let outside = tempfile::tempdir().unwrap();
    let shared = outside.path().join("shared");
    let secret = outside.path().join("secret");
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::create_dir_all(&secret).unwrap();
    std::os::unix::fs::symlink(&secret, shared.join("door")).unwrap();
    let root = rpc(&t, "disk.grant", json!({"path": shared.to_string_lossy()}))
        .await
        .unwrap();
    let root_path = root["path"].as_str().unwrap().to_string();

    let through = rpc(&t, "disk.list", json!({"root": root_path, "dir": "door"}))
        .await
        .unwrap_err();
    assert_eq!(through.key(), Some("server.error.disk_not_allowed"));
}

#[tokio::test]
async fn the_setup_folder_cannot_be_shared() {
    let t = env().await;
    let home = t.paths().home.to_string_lossy().to_string();
    let err = rpc(&t, "disk.grant", json!({"path": home}))
        .await
        .unwrap_err();
    assert_eq!(err.key(), Some("server.error.project_folder_inside"));
    let none = rpc(&t, "disk.grant", json!({"path": "/no/such/folder"}))
        .await
        .unwrap_err();
    assert_eq!(none.key(), Some("server.error.project_folder_missing"));
}

#[tokio::test]
async fn a_linked_project_works_in_the_shared_folder_and_deleting_it_keeps_the_folder() {
    let t = env().await;
    let outside = tempfile::tempdir().unwrap();
    tree(outside.path());
    let root = rpc(
        &t,
        "disk.grant",
        json!({"path": outside.path().to_string_lossy()}),
    )
    .await
    .unwrap();
    let root_path = root["path"].as_str().unwrap().to_string();

    let made = rpc(
        &t,
        "projects.create",
        json!({"name": "site", "source": "link", "path": root_path}),
    )
    .await
    .unwrap();
    assert_eq!(made["state"], "ready");
    let list = rpc(&t, "projects.list", json!({})).await.unwrap();
    let p = &list["items"][0]["projects"][0];
    assert_eq!(p["kind"], "files");
    assert_eq!(p["linked"], true);
    assert_eq!(p["work_dir"], root_path);
    // 사본을 만들지 않는다
    assert!(!t.paths().project_files_dir("acme", "site").exists());

    rpc(&t, "projects.delete", json!({"project": "acme/site"}))
        .await
        .unwrap();
    assert!(Path::new(&root_path).join("README.md").exists());
}

#[tokio::test]
async fn a_folder_that_is_not_shared_cannot_be_linked() {
    let t = env().await;
    let outside = tempfile::tempdir().unwrap();
    let err = rpc(
        &t,
        "projects.create",
        json!({"name": "site", "source": "link", "path": outside.path().to_string_lossy()}),
    )
    .await
    .unwrap_err();
    assert_eq!(err.key(), Some("server.error.disk_not_allowed"));
}

async fn shared(t: &TestCtx, dir: &Path) -> String {
    let root = rpc(t, "disk.grant", json!({"path": dir.to_string_lossy()}))
        .await
        .unwrap();
    root["path"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn create_and_rename_never_overwrite() {
    let t = env().await;
    let outside = tempfile::tempdir().unwrap();
    tree(outside.path());
    let root = shared(&t, outside.path()).await;

    rpc(
        &t,
        "disk.create",
        json!({"root": root, "name": "notes", "kind": "dir"}),
    )
    .await
    .unwrap();
    rpc(
        &t,
        "disk.create",
        json!({"root": root, "dir": "notes", "name": "todo.md", "kind": "file"}),
    )
    .await
    .unwrap();
    assert!(Path::new(&root).join("notes/todo.md").is_file());
    let dup = rpc(
        &t,
        "disk.create",
        json!({"root": root, "name": "README.md", "kind": "file"}),
    )
    .await
    .unwrap_err();
    assert_eq!(dup.key(), Some("server.error.disk_exists"));
    assert_eq!(
        std::fs::read_to_string(Path::new(&root).join("README.md")).unwrap(),
        "hello"
    );

    rpc(
        &t,
        "disk.rename",
        json!({"root": root, "path": "notes/todo.md", "name": "done.md"}),
    )
    .await
    .unwrap();
    assert!(Path::new(&root).join("notes/done.md").is_file());
    let taken = rpc(
        &t,
        "disk.rename",
        json!({"root": root, "path": "notes", "name": "src"}),
    )
    .await
    .unwrap_err();
    assert_eq!(taken.key(), Some("server.error.disk_exists"));
    for bad in ["", "..", "a/b", "a\\b"] {
        let err = rpc(
            &t,
            "disk.rename",
            json!({"root": root, "path": "notes", "name": bad}),
        )
        .await
        .unwrap_err();
        assert_eq!(err.key(), Some("server.error.invalid_name"), "{bad}");
    }
}

#[tokio::test]
async fn copy_keeps_both_and_move_refuses_to_overwrite_or_nest() {
    let t = env().await;
    let outside = tempfile::tempdir().unwrap();
    tree(outside.path());
    let root = shared(&t, outside.path()).await;
    let at = |p: &str| Path::new(&root).join(p);

    // 같은 자리에 복사하면 이름에 번호가 붙는다
    rpc(
        &t,
        "disk.transfer",
        json!({"root": root, "paths": ["README.md", "src"], "to_dir": "", "copy": true}),
    )
    .await
    .unwrap();
    assert!(at("README 2.md").is_file());
    assert!(at("src 2/billing").is_dir());
    assert!(at("src 2/app.ts").is_file());

    rpc(
        &t,
        "disk.transfer",
        json!({"root": root, "paths": ["README 2.md"], "to_dir": "src"}),
    )
    .await
    .unwrap();
    assert!(at("src/README 2.md").is_file());
    assert!(!at("README 2.md").exists());

    std::fs::write(at("app.ts"), "top").unwrap();
    let clash = rpc(
        &t,
        "disk.transfer",
        json!({"root": root, "paths": ["app.ts"], "to_dir": "src"}),
    )
    .await
    .unwrap_err();
    assert_eq!(clash.key(), Some("server.error.disk_exists"));
    assert_eq!(
        std::fs::read_to_string(at("src/app.ts")).unwrap(),
        "export {}"
    );

    let nest = rpc(
        &t,
        "disk.transfer",
        json!({"root": root, "paths": ["src"], "to_dir": "src/billing"}),
    )
    .await
    .unwrap_err();
    assert_eq!(nest.key(), Some("server.error.disk_into_itself"));
}

#[tokio::test]
async fn items_outside_the_shared_folder_cannot_be_changed() {
    let t = env().await;
    let outside = tempfile::tempdir().unwrap();
    let share = outside.path().join("shared");
    let secret = outside.path().join("secret");
    std::fs::create_dir_all(&share).unwrap();
    std::fs::create_dir_all(&secret).unwrap();
    std::fs::write(secret.join("key.txt"), "k").unwrap();
    let root = shared(&t, &share).await;

    for (method, args) in [
        (
            "disk.rename",
            json!({"root": root, "path": "../secret/key.txt", "name": "x"}),
        ),
        (
            "disk.trash",
            json!({"root": root, "paths": ["../secret/key.txt"]}),
        ),
        (
            "disk.transfer",
            json!({"root": root, "paths": ["../secret/key.txt"], "to_dir": ""}),
        ),
        (
            "disk.create",
            json!({"root": root, "dir": "../secret", "name": "x", "kind": "file"}),
        ),
        (
            "disk.path",
            json!({"root": root, "path": "../secret/key.txt"}),
        ),
        // 내준 폴더 자신은 이름을 바꾸거나 버리지 못한다
        ("disk.trash", json!({"root": root, "paths": [""]})),
    ] {
        let err = rpc(&t, method, args).await.unwrap_err();
        assert_eq!(err.key(), Some("server.error.disk_not_allowed"), "{method}");
    }
    assert_eq!(
        std::fs::read_to_string(secret.join("key.txt")).unwrap(),
        "k"
    );
}

#[tokio::test]
async fn the_desktop_folder_is_always_open_and_text_files_are_read_and_written() {
    let t = env().await;
    let roots = rpc(&t, "disk.roots", json!({})).await.unwrap();
    let desk = roots["items"][0]["path"].as_str().unwrap().to_string();
    assert!(
        Path::new(&desk).starts_with(tting_os_platform::canonicalize(&t.paths().home).unwrap())
    );

    rpc(
        &t,
        "disk.create",
        json!({"root": desk, "name": "note.txt", "kind": "file"}),
    )
    .await
    .unwrap();
    let empty = rpc(&t, "disk.read", json!({"root": desk, "path": "note.txt"}))
        .await
        .unwrap();
    assert_eq!(empty["text"], "");

    let saved = rpc(&t, "disk.write", json!({"root": desk, "path": "note.txt", "text": "안녕", "expect_ms": empty["modified_ms"]}))
        .await
        .unwrap();
    let back = rpc(&t, "disk.read", json!({"root": desk, "path": "note.txt"}))
        .await
        .unwrap();
    assert_eq!(back["text"], "안녕");
    assert_eq!(back["modified_ms"], saved["modified_ms"]);

    // 읽은 뒤에 디스크에서 바뀐 파일은 덮어쓰지 않는다
    let stale = saved["modified_ms"].as_u64().unwrap() - 1;
    let lost = rpc(
        &t,
        "disk.write",
        json!({"root": desk, "path": "note.txt", "text": "x", "expect_ms": stale}),
    )
    .await
    .unwrap_err();
    assert_eq!(lost.key(), Some("server.error.disk_changed"));
    assert_eq!(
        std::fs::read_to_string(Path::new(&desk).join("note.txt")).unwrap(),
        "안녕"
    );

    // 바탕화면 폴더는 거둘 수 없다
    rpc(&t, "disk.revoke", json!({"path": desk})).await.unwrap();
    assert_eq!(
        rpc(&t, "disk.roots", json!({})).await.unwrap()["items"][0]["path"],
        desk
    );
}

#[tokio::test]
async fn files_that_are_not_text_or_do_not_exist_are_not_opened() {
    let t = env().await;
    let roots = rpc(&t, "disk.roots", json!({})).await.unwrap();
    let desk = roots["items"][0]["path"].as_str().unwrap().to_string();
    std::fs::write(
        Path::new(&desk).join("image.bin"),
        [0xff_u8, 0xfe, 0x00, 0x80],
    )
    .unwrap();
    std::fs::create_dir(Path::new(&desk).join("folder")).unwrap();

    for path in ["image.bin", "folder"] {
        let err = rpc(&t, "disk.read", json!({"root": desk, "path": path}))
            .await
            .unwrap_err();
        assert_eq!(err.key(), Some("server.error.disk_not_text"), "{path}");
    }
    // 없는 파일에는 쓰지 않는다 (만들기는 disk.create 가 한다)
    let none = rpc(
        &t,
        "disk.write",
        json!({"root": desk, "path": "none.txt", "text": "x"}),
    )
    .await
    .unwrap_err();
    assert_eq!(none.key(), Some("server.error.project_folder_missing"));
}

#[tokio::test]
async fn the_desktop_is_seeded_once_and_deleted_files_do_not_come_back() {
    let t = env().await;
    let files = json!({"files": [{"name": "Welcome.md", "text": "# hi"}, {"name": "../escape.md", "text": "x"}]});
    assert!(rpc(&t, "disk.seed", files).await.is_err());

    let files = json!({"files": [{"name": "Welcome.md", "text": "# hi"}]});
    assert_eq!(
        rpc(&t, "disk.seed", files.clone()).await.unwrap()["seeded"],
        true
    );
    let roots = rpc(&t, "disk.roots", json!({})).await.unwrap();
    let desk = roots["items"][0]["path"].as_str().unwrap().to_string();
    assert_eq!(
        std::fs::read_to_string(Path::new(&desk).join("Welcome.md")).unwrap(),
        "# hi"
    );

    std::fs::remove_file(Path::new(&desk).join("Welcome.md")).unwrap();
    assert_eq!(rpc(&t, "disk.seed", files).await.unwrap()["seeded"], false);
    assert!(!Path::new(&desk).join("Welcome.md").exists());
}
