//! 브라우저에서 마치기를 기다리는 tting 로그인이 `tting.status` 에 보이고, 취소하거나 마치면 사라진다.

use serde_json::{Value, json};
use tting_task_manager_testkit::oauth::{Shape, start};
use tting_task_manager_testkit::{TestCtx, serve};

#[tokio::test]
async fn status_shows_the_sign_in_waiting_in_the_browser_until_it_ends() {
    let f = start(Shape::default()).await;
    let base = f.base();
    let config = format!("language: en\ntting:\n  api_url: {base}\n  mcp_url: {base}/mcp\n");
    let t = TestCtx::new(&config);
    std::fs::create_dir_all(t.paths().config_file().parent().unwrap()).unwrap();
    std::fs::write(t.paths().config_file(), &config).unwrap();
    let app = serve(tting_task_manager_accounts::router(t.ctx.clone())).await;
    let tting = tting_task_manager_tting::rpc(t.ctx.clone());
    let accounts = tting_task_manager_accounts::rpc(t.ctx.clone());
    let status = async || tting.call("tting.status", json!({})).await.unwrap();
    let sign_in = async || {
        let o = tting.call("tting.sign_in", json!({})).await.unwrap();
        o["url"].as_str().unwrap().to_string()
    };
    assert_eq!(status().await["login"], Value::Null);

    let url = sign_in().await;
    let login = status().await["login"].clone();
    assert_eq!(login["provider"], "tting");
    assert_eq!(login["connection"], Value::Null);
    let listed = accounts.call("accounts.list", json!({})).await.unwrap();
    let listed = listed["logins"].as_array().unwrap().clone();
    assert!(
        listed.iter().all(|l| l["provider"] != "tting"),
        "tting 로그인은 연결 목록에 싣지 않는다: {listed:?}"
    );
    let id = json!({"id": login["id"]});
    let again = accounts.call("accounts.login_url", id.clone()).await;
    assert_eq!(again.unwrap()["url"], url.as_str());

    let canceled = accounts.call("accounts.login_cancel", id).await;
    assert_eq!(canceled.unwrap(), json!({"canceled": true}));
    let s = status().await;
    assert_eq!(
        (&s["login"], &s["state"]),
        (&Value::Null, &json!("signed_out"))
    );

    let url = sign_in().await;
    assert_ne!(status().await["login"]["id"], login["id"]);
    let state = url::Url::parse(&url)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.to_string())
        .unwrap();
    let callback = format!("{app}/oauth/callback?state={state}&code=c");
    let page = tting_task_manager_accounts::http()
        .exchange("GET", &callback, &[], None)
        .await
        .unwrap();
    assert_eq!(page.status, 200);
    let s = status().await;
    assert_eq!(
        (&s["login"], &s["state"]),
        (&Value::Null, &json!("signed_in"))
    );
}
