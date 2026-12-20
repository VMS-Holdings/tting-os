//! Explorer 폴더 RPC 와 `folders` 플러그인 자료 옮기기.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_db::rusqlite::Connection;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::TestCtx;

const CONFIG: &str = "workspaces:
  - name: acme
    projects:
      - {name: web}
";
/// `folders` 플러그인 0.1.2 의 `migrations/0001_folders.sql` 그대로.
const PLUGIN_SCHEMA: &str = include_str!("fixtures/folders_plugin_0001.sql");

async fn call(c: &Arc<Ctx>, m: &str, a: Value) -> Value {
    tting_task_manager_app::rpc(c.clone())
        .call(m, a)
        .await
        .unwrap_or_else(|e| panic!("{m}: {e}"))
}

async fn task(c: &Arc<Ctx>, title: &str) -> Value {
    call(
        c,
        "app.capture",
        json!({"title": title, "workspace": "acme"}),
    )
    .await
}

fn by_name<'a>(tree: &'a Value, name: &str) -> &'a Value {
    tree["folders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == name)
        .unwrap_or_else(|| panic!("no folder {name}"))
}

#[tokio::test]
async fn folders_hold_tasks_and_carry_the_project() {
    let t = TestCtx::sqlite(CONFIG).await;
    let c = t.ctx.clone();
    let tree = call(&c, "folders.tree", json!({"workspace": "acme"})).await;
    let web = by_name(&tree, "web");
    assert_eq!(web["kind"], "project");
    assert_eq!(web["project"], "acme/web");
    assert!(tree.get("imported").is_none());

    let made = call(
        &c,
        "folders.create",
        json!({"workspace": "acme", "parent_id": web["id"], "kind": "epic", "name": "Login"}),
    )
    .await;
    let epic = made["id"].as_str().unwrap();
    let a = task(&c, "Sign in form").await;
    let placed = call(
        &c,
        "folders.place",
        json!({"ref": a["ref"], "folder_id": epic}),
    )
    .await;
    assert_eq!(placed["project"], "acme/web");
    assert_eq!(
        call(&c, "app.item", json!({"ref": a["ref"]})).await["item"]["project"],
        "acme/web"
    );

    let moved = call(&c, "folders.move", json!({"id": epic})).await;
    assert_eq!(moved["retagged"], 1);
    assert!(call(&c, "app.item", json!({"ref": a["ref"]})).await["item"]["project"].is_null());

    call(
        &c,
        "folders.update",
        json!({"id": epic, "emoji": "🧪", "name": "Sign in"}),
    )
    .await;
    call(&c, "folders.cell", json!({"workspace": "acme", "container": "desktop", "entry": format!("folder:{epic}"), "x": 2, "y": 1})).await;
    let tree = call(&c, "folders.tree", json!({"workspace": "acme"})).await;
    assert_eq!(by_name(&tree, "Sign in")["emoji"], "🧪");
    assert_eq!(tree["cells"][0]["x"], 2);
    call(&c, "folders.update", json!({"id": epic, "emoji": null})).await;
    let tree = call(&c, "folders.tree", json!({"workspace": "acme"})).await;
    assert!(by_name(&tree, "Sign in")["emoji"].is_null());

    call(&c, "app.delete", json!({"ref": a["ref"]})).await;
    let tree = call(&c, "folders.tree", json!({"workspace": "acme"})).await;
    assert!(
        tree["links"].as_array().unwrap().is_empty(),
        "지운 할 일의 연결은 남지 않는다"
    );
    call(&c, "folders.delete", json!({"id": epic})).await;
}

fn write_plugin_db(c: &Arc<Ctx>, linked_task: &str) -> std::path::PathBuf {
    let file = c.paths.plugin_db_file("folders");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let db = Connection::open(&file).unwrap();
    db.execute_batch(PLUGIN_SCHEMA).unwrap();
    db.execute_batch(
        "INSERT INTO window_folder_kinds (id, workspace, name, emoji, sort) VALUES ('k-bugs', 'acme', 'Auth bugs', '🐞', 100);
         INSERT INTO window_folders (id, workspace, project, parent_id, kind, name, emoji) VALUES
           ('p-web', 'acme', 'acme/web', NULL, 'project', 'web', '🕸️'),
           ('f-login', 'acme', 'acme/web', 'p-web', 'epic', 'Login', NULL),
           ('f-inbox', 'acme', NULL, NULL, 'k-bugs', 'Inbox', '📥'),
           ('f-old', 'acme', NULL, NULL, 'folder', 'Old', NULL);
         UPDATE window_folders SET archived_at = 1 WHERE id = 'f-old';
         INSERT INTO window_icon_cells (workspace, container, entry, cell_x, cell_y) VALUES
           ('acme', 'desktop', 'folder:f-inbox', 3, 0), ('acme', 'folder:p-web', 'folder:f-login', 1, 1);",
    )
    .unwrap();
    db.execute("INSERT INTO window_task_folders (task_id, folder_id) VALUES (?1, 'f-login'), ('gone-task', 'f-inbox')", [linked_task]).unwrap();
    drop(db);
    file
}

#[tokio::test]
async fn plugin_folders_move_once_and_the_source_file_stays() {
    let t = TestCtx::sqlite(CONFIG).await;
    let c = t.ctx.clone();
    // 앱에 이미 같은 이름의 폴더와 project 폴더가 있다
    call(&c, "folders.tree", json!({"workspace": "acme"})).await;
    call(
        &c,
        "folders.create",
        json!({"workspace": "acme", "name": "Inbox"}),
    )
    .await;
    let a = task(&c, "Sign in form").await;
    let file = write_plugin_db(&c, a["id"].as_str().unwrap());
    let before = std::fs::read(&file).unwrap();

    let tree = call(&c, "folders.tree", json!({"workspace": "acme"})).await;
    assert_eq!(
        tree["imported"], 3,
        "Login · Inbox · Old (project 폴더는 앱 것에 잇는다)"
    );
    let web = by_name(&tree, "web");
    assert_eq!(web["emoji"], "🕸️");
    let login = by_name(&tree, "Login");
    assert_eq!(login["id"], "f-login");
    assert_eq!(login["parent_id"], web["id"]);
    let inbox = by_name(&tree, "Inbox 2");
    assert_eq!(inbox["kind"], "k-bugs");
    assert!(
        tree["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["id"] == "k-bugs" && k["name"] == "Auth bugs")
    );
    assert!(!by_name(&tree, "Old")["archived_at"].is_null());
    assert_eq!(
        tree["links"],
        json!([{"task_id": a["id"], "folder_id": "f-login"}])
    );
    let cells = tree["cells"].as_array().unwrap();
    assert!(cells.iter().any(|x| x["container"]
        == format!("folder:{}", web["id"].as_str().unwrap())
        && x["entry"] == "folder:f-login"));
    assert!(
        cells
            .iter()
            .any(|x| x["entry"] == "folder:f-inbox" && x["x"] == 3)
    );

    assert_eq!(
        std::fs::read(&file).unwrap(),
        before,
        "원본 파일은 그대로다"
    );
    let again = call(&c, "folders.tree", json!({"workspace": "acme"})).await;
    assert!(again.get("imported").is_none(), "한 번만 옮긴다");
    assert_eq!(
        again["folders"].as_array().unwrap().len(),
        tree["folders"].as_array().unwrap().len()
    );
}

#[tokio::test]
async fn a_plugin_file_without_tables_is_left_alone() {
    let t = TestCtx::sqlite(CONFIG).await;
    let c = t.ctx.clone();
    let file = c.paths.plugin_db_file("folders");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    Connection::open(&file)
        .unwrap()
        .execute_batch("CREATE TABLE other (x INTEGER);")
        .unwrap();
    let tree = call(&c, "folders.tree", json!({"workspace": "acme"})).await;
    assert_eq!(tree["imported"], 0);
    assert_eq!(tree["folders"].as_array().unwrap().len(), 1);
}
