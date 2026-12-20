//! vault.save · set_default · delete — 로컬 폴더와 index.json 만 바꾼다.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::TestCtx;

async fn call(c: &Arc<Ctx>, m: &str, a: Value) -> Result<Value, tting_task_manager_base::AppError> {
    tting_task_manager_vault::rpc(c.clone()).call(m, a).await
}

fn names(c: &Arc<Ctx>) -> Vec<(String, bool)> {
    let cfg = c.config();
    let def = cfg.default_vault().map(str::to_string);
    cfg.vaults
        .keys()
        .map(|n| (n.clone(), def.as_deref() == Some(n)))
        .collect()
}

#[tokio::test]
async fn save_default_delete() {
    let t = TestCtx::new("{}");
    let c = t.ctx.clone();
    call(&c, "vault.save", json!({"name": "work", "title": "Work"}))
        .await
        .unwrap();
    call(&c, "vault.save", json!({"name": "notes"}))
        .await
        .unwrap();
    assert!(c.paths.vault_dir("work").join("index.json").exists());
    let list = call(&c, "vault.list", json!({})).await.unwrap();
    assert!(
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["name"] == "work" && v["title"] == "Work")
    );

    call(&c, "vault.set_default", json!({"name": "work"}))
        .await
        .unwrap();
    assert!(names(&c).contains(&("work".into(), true)));

    let e = call(&c, "vault.delete", json!({"name": "work"}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.vault_is_default"));

    std::fs::write(c.paths.vault_dir("notes").join("a.md"), "# a").unwrap();
    let e = call(&c, "vault.delete", json!({"name": "notes"}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.vault_not_empty"));
    std::fs::remove_file(c.paths.vault_dir("notes").join("a.md")).unwrap();
    call(&c, "vault.delete", json!({"name": "notes"}))
        .await
        .unwrap();
    assert!(!c.paths.vault_dir("notes").exists());

    let e = call(&c, "vault.save", json!({"name": "../x"}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.invalid_vault_name"));
}
