//! 실제 GitHub 레지스트리에서 설치해 샌드박스 안에서 실행. 네트워크 · 모델 · edge-tts · ffmpeg · git · uv 가 필요해
//! `cargo test -p tting-task-manager-plugins --test real_registry -- --ignored --nocapture` 일 때만 돈다.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tting_task_manager_config::{Config, Paths};
use tting_task_manager_plugins::PluginService;
use tting_task_manager_plugins::registry::Remote;

const JOB_TIMEOUT: Duration = Duration::from_secs(900);

async fn wait_job(svc: &PluginService, id: &str, method: &str) -> Value {
    let start = Instant::now();
    loop {
        let v = svc.call(id, method, json!({})).await.unwrap();
        if v["job"].is_null() {
            return v;
        }
        assert!(
            start.elapsed() < JOB_TIMEOUT,
            "{id} job did not finish: {v}"
        );
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// 바깥 GitHub 모델 대신 쓰는 file:// 저장소. 종목마다 점수 1 을 낸다.
fn local_model(root: &Path) -> (String, String) {
    std::fs::create_dir_all(root).unwrap();
    std::fs::write(
        root.join("model.py"),
        "import csv, json, sys\nrows = list(csv.DictReader(open(sys.argv[1])))\njson.dump({'signals': {r['ticker']: 1.0 for r in rows}}, open(sys.argv[2], 'w'))\n",
    )
    .unwrap();
    git(root, &["init", "-q"]);
    git(root, &["add", "."]);
    git(
        root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-qm",
            "m",
        ],
    );
    let commit = git(root, &["rev-parse", "HEAD"]);
    (format!("file://{}", root.display()), commit)
}

#[tokio::test]
#[ignore = "network"]
async fn installs_and_runs_every_registry_plugin() {
    assert!(tting_task_manager_platform::sandbox::is_enforced());
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::at(home.path(), tting_task_manager_testkit::repo_root());
    paths.ensure().unwrap();
    let mut cfg = Config::default();
    cfg.vaults.insert(
        "default".into(),
        tting_task_manager_config::VaultConfig {
            default: true,
            ..Default::default()
        },
    );
    let ctx = tting_task_manager_runtime::Ctx::for_test(paths.clone(), cfg, Default::default());
    let keys = tting_task_manager_plugins::keys::REGISTRY_PUBLIC_KEYS
        .iter()
        .map(|k| k.to_string())
        .collect();
    let svc: Arc<PluginService> = PluginService::new(ctx, Remote::github(), keys);
    let catalog = svc.catalog(true).await.unwrap();
    assert!(
        catalog["registry"]["error"].is_null() && catalog["registry"]["stale"].is_null(),
        "{catalog}"
    );
    let ids: Vec<String> = catalog["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["available"] == true)
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect();
    for want in ["hello", "daily_article", "stock_quant_investing"] {
        assert!(
            ids.contains(&want.to_string()),
            "{want} is not in the registry"
        );
    }
    for id in &ids {
        let ask = svc.install(id, None, None).await.unwrap();
        let done = svc
            .install(id, None, ask["consent"].as_str())
            .await
            .unwrap();
        assert_eq!(done["status"], "installed", "{id}: {done}");
        eprintln!("installed {id} {}", done["version"]);
    }

    let r = svc
        .call("hello", "greet", json!({"name": "Ana"}))
        .await
        .unwrap();
    eprintln!("hello.greet → {r}");
    assert!(r["text"].as_str().unwrap().contains("Ana"));

    svc.configure("daily_article", "max_shorts", json!(1), None)
        .await
        .unwrap();
    let source = svc
        .call(
            "daily_article",
            "add_source",
            json!({"url": "https://blog.rust-lang.org/feed.xml"}),
        )
        .await
        .unwrap();
    eprintln!("daily_article.add_source → {source}");
    let ov = wait_job(&svc, "daily_article", "overview").await;
    eprintln!("daily_article.overview → {ov}");
    assert!(ov["sources"][0]["error"].is_null(), "{ov}");
    let item = ov["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["status"] == "ready")
        .cloned()
        .unwrap_or_else(|| panic!("no ready item: {ov}"));
    let exp = svc
        .call("daily_article", "export", json!({"id": item["id"]}))
        .await
        .unwrap();
    eprintln!("daily_article.export → {exp}");
    let ov = wait_job(&svc, "daily_article", "overview").await;
    let done = ov["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == item["id"])
        .unwrap();
    assert_eq!(done["has_video"], true, "{done}");
    assert_eq!(done["saved"], true, "{done}");
    assert!(paths.vault_dir("default").join("daily_article").is_dir());
    let frame = svc.frame("daily_article", None).await.unwrap();
    assert!(frame["locale_messages"]["name"].is_string());

    let sq = "stock_quant_investing";
    for (k, v) in [
        ("model", json!("off")),
        ("universe_size", json!(3)),
        ("markets", json!("us")),
    ] {
        svc.configure(sq, k, v, None).await.unwrap();
    }
    let model_dir = home.path().join("outside/model");
    let (repo, commit) = local_model(&model_dir);
    let added = svc
        .call(
            sq,
            "quant_add",
            json!({"repo": repo, "commit": commit, "entry": "model.py"}),
        )
        .await
        .unwrap();
    eprintln!("{sq}.quant_add → {added}");
    // 내장 모델을 끄면 바깥 모델이 첫 리포트부터 운용 칸에 들어간다.
    for builtin in [
        "momentum",
        "low_volatility",
        "near_high",
        "reversal",
        "trend",
    ] {
        svc.call(sq, "quant_toggle", json!({"id": builtin, "enabled": false}))
            .await
            .unwrap();
    }
    svc.call(sq, "run_now", json!({"market": "us"}))
        .await
        .unwrap();
    let st = wait_job(&svc, sq, "status").await;
    eprintln!("{sq}.status → {st}");
    let rep = svc
        .call(sq, "report", json!({"market": "us"}))
        .await
        .unwrap();
    eprintln!("{sq}.report → {rep}");
    assert!(!rep["items"].as_array().unwrap().is_empty(), "{rep}");
    assert!(rep["vault_file"].is_string(), "{rep}");
    assert!(
        paths
            .plugin_data_dir(sq)
            .join("quant/models/outside-model/work/signals.json")
            .is_file(),
        "the external model ran through host.run"
    );
    let models = rep["quant_models"].to_string();
    assert!(
        models.contains(&added["id"].as_str().unwrap_or("model").to_string()),
        "{rep}"
    );

    let list = svc.list().await.unwrap();
    for item in list["items"].as_array().unwrap() {
        assert!(item["error"].is_null(), "{item}");
    }
    for id in ["hello", "daily_article", sq] {
        assert!(paths.plugin_db_file(id).is_file(), "{id} storage file");
    }
    svc.shutdown_all().await;
}
