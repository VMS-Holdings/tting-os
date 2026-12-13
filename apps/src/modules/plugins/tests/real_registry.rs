//! 실제 GitHub 레지스트리에서 설치 · 실행. 네트워크가 필요해 `TTING_OS_NET_TESTS=1` 일 때만 돈다.

use serde_json::json;
use tting_os_config::{Config, Paths};
use tting_os_plugins::PluginService;
use tting_os_plugins::registry::Remote;

fn enabled() -> bool {
    std::env::var("TTING_OS_NET_TESTS").as_deref() == Ok("1")
}

#[tokio::test]
async fn installs_and_runs_every_registry_plugin() {
    if !enabled() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::at(home.path(), tting_os_testkit::repo_root());
    paths.ensure().unwrap();
    let ctx = tting_os_runtime::Ctx::for_test(paths.clone(), Config::default(), None, None, None);
    let keys = tting_os_plugins::keys::REGISTRY_PUBLIC_KEYS
        .iter()
        .map(|k| k.to_string())
        .collect();
    let svc = PluginService::new(ctx, Remote::github(), keys);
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
    assert!(ids.contains(&"hello".to_string()));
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
    if ids.contains(&"daily_article".to_string()) {
        let r = svc
            .call("daily_article", "overview", json!({}))
            .await
            .unwrap();
        eprintln!("daily_article.overview → {r}");
        assert!(r.is_object());
        let frame = svc.frame("daily_article").await.unwrap();
        assert!(frame["locale_messages"]["name"].is_string());
    }
    let list = svc.list().await.unwrap();
    for item in list["items"].as_array().unwrap() {
        assert!(item["error"].is_null(), "{item}");
    }
    svc.shutdown_all().await;
}
