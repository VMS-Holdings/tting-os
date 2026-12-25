//! 역할 스킬 RPC: 고치기 · 만들기 · 가져오기 · 되돌리기 · 지우기. 앱에 든 폴더(`apps/skills`)는 바뀌지 않는다.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_model::LiveModel;
use tting_task_manager_server_kit::{Rpc, as_screen};
use tting_task_manager_skillhub::{Homes, Outside, hub_with};
use tting_task_manager_testkit::TestCtx;

struct Rig {
    rpc: Rpc,
    t: TestCtx,
    agents: tempfile::TempDir,
    opened: Arc<Mutex<Vec<PathBuf>>>,
}

impl Rig {
    async fn new() -> Self {
        let t = TestCtx::sqlite("{}").await;
        let agents = tempfile::tempdir().unwrap();
        let opened: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let seen = opened.clone();
        let out = Outside {
            homes: Homes::at(agents.path()),
            model: Arc::new(LiveModel),
            reveal: Arc::new(move |p: &Path| {
                seen.lock().unwrap().push(p.to_path_buf());
                Ok(())
            }),
            cli: agents.path().join("app"),
        };
        hub_with(&t.ctx, out);
        let rpc = tting_task_manager_skillhub::rpc(t.ctx.clone());
        Self {
            rpc,
            t,
            agents,
            opened,
        }
    }

    async fn call(&self, method: &str, args: Value) -> AppResult<Value> {
        as_screen(self.rpc.call(&format!("role_skills.{method}"), args)).await
    }

    async fn ok(&self, method: &str, args: Value) -> Value {
        self.call(method, args).await.unwrap()
    }

    fn copy(&self, name: &str) -> PathBuf {
        let root = self.t.paths().user_skills_dir();
        root.join("role-skills").join(name)
    }

    fn retired(&self) -> Vec<String> {
        let dir = self.t.paths().skill_library_dir();
        std::fs::read_dir(dir.join(".removed/role-skills"))
            .map(|rd| {
                let names = rd.flatten().map(|e| e.file_name());
                names.map(|n| n.to_string_lossy().into_owned()).collect()
            })
            .unwrap_or_default()
    }

    fn on(&self, role: &str, name: &str) -> Option<bool> {
        let cfg = self.t.ctx.config();
        cfg.roles.get(role)?.skills.get(name).copied()
    }
}

#[tokio::test]
async fn a_bundled_skill_is_edited_as_a_copy_and_reset() {
    let r = Rig::new().await;
    let all = r.ok("list", json!({})).await;
    let items = all["items"].as_array().unwrap();
    let writing = items.iter().find(|i| i["name"] == "writing").unwrap();
    assert_eq!(writing["roles"], json!(["learning"]));
    assert_eq!(
        (&writing["edited"], &writing["custom"]),
        (&json!(false), &json!(false))
    );
    assert!(writing["tokens"].as_u64().unwrap() > 100);

    let at = json!({"name": "writing", "path": "SKILL.md"});
    let file = r.ok("read", at.clone()).await;
    assert_eq!(file["text"], file["original"]);
    let text = format!("{}\nMine.\n", file["text"].as_str().unwrap());
    let save = json!({"name": "writing", "path": "SKILL.md", "text": text, "was": file["text"]});
    let v = r.ok("save", save.clone()).await;
    let twice = r.call("save", save.clone()).await.unwrap_err();
    assert_eq!(
        twice.key(),
        Some("server.error.role_skill_file_changed"),
        "읽은 뒤에 바뀐 글은 덮지 않는다"
    );
    assert_eq!(v["edited"], true);
    let files = v["files"].as_array().unwrap();
    let changed: Vec<_> = files.iter().filter(|f| f["edited"] == true).collect();
    assert_eq!(
        (changed.len(), &changed[0]["path"]),
        (1, &json!("SKILL.md"))
    );
    assert!(r.copy("writing").join("SKILL.md").is_file());
    let again = r.ok("read", at).await;
    assert_ne!(again["text"], again["original"]);

    r.ok("reveal", json!({"name": "writing"})).await;
    assert_eq!(*r.opened.lock().unwrap(), [r.copy("writing")]);

    assert!(r.call("delete", json!({"name": "writing"})).await.is_err());
    let v = r.ok("reset", json!({"name": "writing"})).await;
    assert_eq!(v["edited"], false);
    assert!(!r.copy("writing").exists());
    assert_eq!(r.retired().len(), 1, "고친 글은 보관함에 남는다");

    // 화면이 아닌 곳에서는 글을 읽거나 바꿀 수 없다
    for (method, args) in [
        ("save", save),
        ("read", json!({"name": "writing", "path": "SKILL.md"})),
        ("create", json!({"name": "x", "description": "d"})),
    ] {
        let direct = r.rpc.call(&format!("role_skills.{method}"), args).await;
        assert_eq!(direct.unwrap_err().code(), "forbidden", "{method}");
    }
}

#[tokio::test]
async fn my_skills_are_made_imported_into_a_role_and_deleted() {
    let r = Rig::new().await;
    let new = json!({"name": "release-notes", "description": "Writes release notes.", "role": "developer"});
    let v = r.ok("create", new.clone()).await;
    assert_eq!(
        (&v["custom"], &v["roles"]),
        (&json!(true), &json!(["developer"]))
    );
    assert_eq!(r.on("developer", "release-notes"), Some(true));
    let e = r.call("create", new).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.role_skill_exists"));
    for bad in [
        json!({"name": "Bad Name", "description": "d"}),
        json!({"name": "writing", "description": "d"}),
        json!({"name": "ok", "description": " "}),
        json!({"name": "ok", "description": "d", "role": "nobody"}),
    ] {
        assert!(r.call("create", bad.clone()).await.is_err(), "{bad}");
    }
    assert!(!r.copy("ok").exists());

    r.ok(
        "save",
        json!({"name": "release-notes", "path": "references/a.md", "text": "a"}),
    )
    .await;
    let v = r
        .ok(
            "delete_file",
            json!({"name": "release-notes", "path": "references/a.md"}),
        )
        .await;
    assert_eq!(v["files"].as_array().unwrap().len(), 1);

    let mine = r.agents.path().join(".claude/skills/My_Notes");
    std::fs::create_dir_all(mine.join("scripts")).unwrap();
    std::fs::write(
        mine.join("SKILL.md"),
        "---\nname: x\ndescription: Notes.\n---\nbody\n",
    )
    .unwrap();
    std::fs::write(mine.join("scripts/run.sh"), "echo\n").unwrap();
    let from = json!({"key": "claude:My_Notes", "role": "life"});
    let v = r.ok("import", from.clone()).await;
    assert_eq!(
        (&v["name"], &v["roles"]),
        (&json!("my-notes"), &json!(["life"]))
    );
    assert_eq!(v["files"].as_array().unwrap().len(), 2);
    assert!(
        r.call("import", from).await.is_err(),
        "같은 이름은 덮지 않는다"
    );
    assert!(mine.join("SKILL.md").is_file());

    r.ok("delete", json!({"name": "my-notes"})).await;
    assert_eq!(r.on("life", "my-notes"), None);
    assert!(!r.copy("my-notes").exists());
    assert_eq!(r.retired().len(), 1);
    assert!(r.call("get", json!({"name": "my-notes"})).await.is_err());
}
