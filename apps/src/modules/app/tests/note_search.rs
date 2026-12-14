//! Note 페이지 검색: 색인기가 vault `note/` 를 훑어 `app.search` 의 `pages` 칸에 걸리게 한다.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_os_runtime::Ctx;
use tting_os_testkit::TestCtx;

async fn vault(c: &Arc<Ctx>, m: &str, a: Value) -> Value {
    tting_os_vault::rpc(c.clone())
        .call(m, a)
        .await
        .unwrap_or_else(|e| panic!("{m}: {e:?}"))
}

async fn pages(c: &Arc<Ctx>, q: &str) -> (Vec<String>, Value) {
    let v = tting_os_app::rpc(c.clone())
        .call("app.search", json!({"q": q, "sections": ["pages"]}))
        .await
        .unwrap();
    let hits = v["sections"]["pages"].clone();
    let refs = hits
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["ref"].as_str().unwrap().to_string())
        .collect();
    (refs, v)
}

async fn setup() -> (TestCtx, Arc<Ctx>) {
    let t = TestCtx::sqlite("{}").await;
    let c = t.ctx.clone();
    vault(&c, "vault.save", json!({"name": "work"})).await;
    vault(
        &c,
        "note.create",
        json!({"title": "회의 노트", "body": "배포 일정은 금요일로 정했다"}),
    )
    .await;
    vault(
        &c,
        "note.create",
        json!({"parent": "회의-노트", "title": "12월", "body": "광고 예산을 다시 본다"}),
    )
    .await;
    vault(
        &c,
        "note.create",
        json!({"title": "議事録", "body": "来週の打ち合わせで東京オフィスの移転を決める"}),
    )
    .await;
    (t, c)
}

#[tokio::test]
async fn pages_found_through_index_and_follow_changes() {
    let (_t, c) = setup().await;
    let job = tting_os_index::open(&c, None).await.unwrap();
    job.rebuild().await.unwrap();

    let (refs, v) = pages(&c, "배포 일정").await;
    assert_eq!(v["preparing"], false);
    assert_eq!(refs, vec!["work/회의-노트"]);
    assert_eq!(
        v["sections"]["pages"][0]["route"],
        json!({"screen": "note", "vault": "work", "key": "회의-노트"})
    );

    let (refs, _) = pages(&c, "東京オフィス").await;
    assert_eq!(refs, vec!["work/議事録"]);

    let (_, v) = pages(&c, "광고 예산").await;
    assert_eq!(v["sections"]["pages"][0]["ref"], "work/회의-노트/12월");
    assert_eq!(v["sections"]["pages"][0]["context"], "회의 노트");

    vault(
        &c,
        "note.save",
        json!({"path": "회의-노트/12월", "body": "채용 계획을 정리한다"}),
    )
    .await;
    assert!(job.run_once().await.unwrap() >= 1);
    assert!(pages(&c, "광고 예산").await.0.is_empty());
    assert_eq!(pages(&c, "채용 계획").await.0, vec!["work/회의-노트/12월"]);

    vault(&c, "note.delete", json!({"path": "회의-노트"})).await;
    job.run_once().await.unwrap();
    assert!(pages(&c, "배포 일정").await.0.is_empty());
    assert!(pages(&c, "채용 계획").await.0.is_empty());

    let trash = vault(&c, "note.trash", json!({})).await;
    let id = trash["items"][0]["id"].as_str().unwrap().to_string();
    vault(&c, "note.restore", json!({"id": id})).await;
    job.run_once().await.unwrap();
    assert_eq!(pages(&c, "배포 일정").await.0, vec!["work/회의-노트"]);
    assert_eq!(pages(&c, "채용 계획").await.0, vec!["work/회의-노트/12월"]);
}

#[tokio::test]
async fn rebuild_and_restart_drop_pages_deleted_meanwhile() {
    let (_t, c) = setup().await;
    let job = tting_os_index::open(&c, None).await.unwrap();
    job.rebuild().await.unwrap();
    assert_eq!(pages(&c, "東京オフィス").await.0.len(), 1);

    // 앱이 꺼진 사이에 지운 페이지: 새 색인기는 지문 표 없이 색인과 파일을 처음부터 맞춘다.
    drop(job);
    vault(&c, "note.delete", json!({"path": "議事録"})).await;
    let job = tting_os_index::open(&c, None).await.unwrap();
    job.run_once().await.unwrap();
    assert!(pages(&c, "東京オフィス").await.0.is_empty());

    job.rebuild().await.unwrap();
    assert!(pages(&c, "東京オフィス").await.0.is_empty());
    assert_eq!(pages(&c, "배포 일정").await.0, vec!["work/회의-노트"]);
}

#[tokio::test]
async fn pages_found_from_files_while_index_is_preparing() {
    let (_t, c) = setup().await;
    let (refs, v) = pages(&c, "12월").await;
    assert_eq!(v["preparing"], true);
    assert_eq!(refs, vec!["work/회의-노트/12월"]);
    assert_eq!(pages(&c, "東京").await.0, vec!["work/議事録"]);
}
