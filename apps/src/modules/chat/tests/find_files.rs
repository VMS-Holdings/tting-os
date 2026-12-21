//! 대화가 글로 적은 상대 경로가 가리키는 파일 (`chat.find_files`).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use tting_task_manager_chat::{NewSession, rpc, store};
use tting_task_manager_testkit::TestCtx;

struct Chat<'a> {
    t: &'a TestCtx,
    id: String,
}

impl<'a> Chat<'a> {
    async fn new(t: &'a TestCtx, cwd: &Path) -> Self {
        let s = store::create(
            t.ctx.app_sqlite().unwrap(),
            NewSession {
                kind: "app".into(),
                cwd: Some(cwd.to_string_lossy().into_owned()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        Self { t, id: s.id }
    }

    async fn add(&self, role: &str, text: &str, meta: Value) -> i64 {
        store::add_message(
            self.t.ctx.app_sqlite().unwrap(),
            &self.id,
            role,
            Some(text),
            meta,
        )
        .await
        .unwrap()
    }

    async fn cd(&self, dir: &Path) {
        let input = json!({ "command": format!("cd '{}' && ls", dir.display()) });
        let meta = json!({ "tool": { "id": "t", "name": "Bash", "input": input } });
        self.add("tool", "Bash: cd", meta).await;
    }

    async fn says(&self, text: &str) -> i64 {
        self.add("assistant", text, json!({})).await
    }

    async fn find(&self, paths: &[(Option<i64>, &str)]) -> Vec<Option<PathBuf>> {
        let asked: Vec<Value> = paths
            .iter()
            .map(|(seq, path)| json!({ "seq": seq, "path": path }))
            .collect();
        let args = json!({ "session": self.id, "paths": asked });
        let got = rpc(self.t.ctx.clone())
            .call("chat.find_files", args)
            .await
            .unwrap();
        let items = got["items"].as_array().unwrap().clone();
        assert!(
            items.iter().all(|i| i["file"].is_string()),
            "찾은 것만 답한다"
        );
        asked
            .iter()
            .map(|a| {
                let hit = items
                    .iter()
                    .find(|i| i["seq"] == a["seq"] && i["path"] == a["path"])?;
                Some(PathBuf::from(hit["file"].as_str().unwrap()))
            })
            .collect()
    }
}

fn put(p: PathBuf) -> PathBuf {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "x").unwrap();
    p
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output();
    assert!(out.unwrap().status.success(), "git {args:?}");
}

/// 폴더 하나에 `sub` 와 파일을 둔다. 돌려주는 것은 답이 될 파일.
fn work(root: &Path, file: &str, repo: &str) -> Option<PathBuf> {
    std::fs::create_dir_all(root.join("sub")).unwrap();
    let at = match file {
        "in_dir" => Some("sub/src/app.ts"),
        "above_dir" => Some("src/app.ts"),
        "only_suffix" | "two_suffix" => Some("pkg/x/src/app.ts"),
        _ => None,
    };
    let made = at.map(|p| put(root.join(p)));
    if file == "two_suffix" {
        put(root.join("pkg/y/src/app.ts"));
    }
    if repo == "git" {
        git(root, &["init", "-q"]);
        git(root, &["add", "-A"]);
    }
    made
}

// pairwise: file(6) × written(3) × repo(2) × when(3) = 19 묶음
#[tokio::test]
async fn pairwise_where_the_file_is_by_how_it_is_written() {
    let t = TestCtx::sqlite("{}").await;
    let tmp = tempfile::tempdir().unwrap();
    let cases = [
        ("in_dir", "plain", "git", "before", true),
        ("in_dir", "dot_slash", "plain", "after", true),
        ("in_dir", "parent", "plain", "newer_copy", true),
        // 저장소가 아니면 윗 폴더로 올라가지 않는다
        ("above_dir", "plain", "plain", "before", false),
        // `./` · `../` 는 그 폴더에서만 본다
        ("above_dir", "dot_slash", "git", "newer_copy", false),
        ("above_dir", "parent", "git", "after", true),
        ("only_suffix", "plain", "git", "after", true),
        ("only_suffix", "dot_slash", "plain", "before", false),
        ("only_suffix", "parent", "git", "before", false),
        // 끝이 같은 파일이 둘이면 고르지 않는다
        ("two_suffix", "plain", "git", "newer_copy", false),
        ("two_suffix", "dot_slash", "plain", "before", false),
        ("two_suffix", "parent", "git", "after", false),
        ("in_cwd", "plain", "git", "before", true),
        ("in_cwd", "dot_slash", "plain", "after", true),
        ("in_cwd", "parent", "git", "newer_copy", true),
        ("missing", "plain", "git", "before", false),
        ("missing", "dot_slash", "plain", "after", false),
        ("missing", "parent", "git", "newer_copy", false),
        ("only_suffix", "plain", "git", "newer_copy", true),
        // 조합에 없지만 규칙의 나머지 반쪽: 저장소 안에서는 윗 폴더도 본다
        ("above_dir", "plain", "git", "before", true),
    ];
    for (i, (file, written, repo, when, found)) in cases.into_iter().enumerate() {
        let name = format!("{i} {file} × {written} × {repo} × {when}");
        let base = tmp.path().join(i.to_string());
        let (cwd, one, two) = (base.join("cwd"), base.join("one"), base.join("two"));
        std::fs::create_dir_all(&cwd).unwrap();
        let mut want = work(&one, file, repo);
        if file == "in_cwd" {
            want = Some(put(cwd.join("src/app.ts")));
        }
        let chat = Chat::new(&t, &cwd).await;
        if when != "after" {
            chat.cd(&one.join("sub")).await;
        }
        if when == "newer_copy" {
            want = work(&two, file, repo).or(want);
            chat.cd(&two.join("sub")).await;
        }
        let path = match (written, file) {
            ("plain", _) => "src/app.ts",
            ("dot_slash", _) => "./src/app.ts",
            (_, "in_dir") => "../sub/src/app.ts",
            (_, "in_cwd") => "../cwd/src/app.ts",
            _ => "../src/app.ts",
        };
        let seq = chat.says(path).await;
        if when == "after" {
            chat.cd(&one.join("sub")).await;
        }
        let got = chat.find(&[(Some(seq), path)]).await.remove(0);
        assert_eq!(got, want.filter(|_| found), "{name}");
    }
}

/// 같은 저장소의 다른 worktree 로 옮겨 갔으면, 글을 쓸 때 있던 쪽의 파일이다.
#[tokio::test]
async fn each_message_points_into_the_folder_of_its_own_time() {
    let t = TestCtx::sqlite("{}").await;
    let tmp = tempfile::tempdir().unwrap();
    let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
    let (in_a, in_b) = (put(a.join("src/app.ts")), put(b.join("src/app.ts")));
    let chat = Chat::new(&t, tmp.path()).await;
    chat.cd(&a).await;
    let first = chat.says("src/app.ts").await;
    chat.cd(&b).await;
    let second = chat.says("src/app.ts").await;
    let p = "src/app.ts";
    let got = chat
        .find(&[(Some(first), p), (Some(second), p), (None, p)])
        .await;
    assert_eq!(got, [Some(in_a), Some(in_b.clone()), Some(in_b)]);
}

/// 파일을 읽고 쓴 도구의 폴더도 일한 폴더다. 입력이 커서 줄 글에만 남은 명령도 읽는다.
#[tokio::test]
async fn file_tools_and_commands_kept_only_as_text_count_as_work() {
    let t = TestCtx::sqlite("{}").await;
    let tmp = tempfile::tempdir().unwrap();
    let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
    let read = put(a.join("src/lib.rs"));
    let (beside, moved) = (put(a.join("src/ui/x.rs")), put(b.join("conf/y.yml")));
    let chat = Chat::new(&t, &tmp.path().join("cwd")).await;
    let tool =
        |name: &str, input: Value| json!({ "tool": { "id": "t", "name": name, "input": input } });
    chat.add("tool", "Read", tool("Read", json!({ "file_path": read })))
        .await;
    let line = format!("Bash: cd '{}' && python3 - <<'X'", b.display());
    chat.add("tool", &line, tool("Bash", Value::Null)).await;
    let got = chat.find(&[(None, "ui/x.rs"), (None, "conf/y.yml")]).await;
    assert_eq!(got, [Some(beside), Some(moved)]);
}

/// 상대 경로가 아닌 것은 있어도 답하지 않는다. `//서버` 는 Windows 에서 보기만 해도 그 서버에 로그인한다.
#[tokio::test]
async fn only_relative_paths_are_answered() {
    let t = TestCtx::sqlite("{}").await;
    let tmp = tempfile::tempdir().unwrap();
    let real = put(tmp.path().join("src/app.ts"));
    let chat = Chat::new(&t, tmp.path()).await;
    let abs = real.to_string_lossy().into_owned();
    let long = format!("src/{}.ts", "a".repeat(5_000));
    let bad = [
        "",
        "~/src/app.ts",
        "//server/share/a.ts",
        r"\\server\share\a.ts",
        "src",
        "src/\0.ts",
        "x/C:/src/app.ts",
        &abs,
        &long,
    ];
    let asked: Vec<_> = bad.iter().map(|p| (None, *p)).collect();
    assert_eq!(chat.find(&asked).await, vec![None; bad.len()]);
    assert_eq!(chat.find(&[(None, "src/app.ts")]).await, [Some(real)]);
}
