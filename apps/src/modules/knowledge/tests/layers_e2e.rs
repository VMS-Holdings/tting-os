//! e2e: 시간 롤업 · 커뮤니티 요약 · app 상태 거울 · 진화 제안 · 후보 감쇠(GC).

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use chrono::{Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_knowledge::memory::{self, Judge, RememberArgs};
use tting_task_manager_knowledge::nodes;
use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::repo_root;

use common::{app_exec, app_text, idx};

const CONFIG: &str = r#"
people:
  - handle: alex
    me: true
vaults:
  work:
    title: window
    default: true
  home:
    title: 개인
    personal: true
"#;

struct FakeCount(Value, AtomicUsize);

#[async_trait]
impl JsonModel for FakeCount {
    async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
        assert!(c.input.contains("members"));
        self.1.fetch_add(1, Ordering::SeqCst);
        Ok(ModelOutput {
            value: self.0.clone(),
            cost_usd: 0.0,
            engine: Engine::Claude,
        })
    }
}

fn episodic(vdir: &Path, rel: &str, typ: &str, title: &str, days_ago: i64, extra: &str) {
    let at = tting_task_manager_vault::kst_iso(Utc::now() - Duration::days(days_ago));
    let p = vdir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(
        &p,
        format!("---\ntype: {typ}\nid: {}\ntitle: {title}\n{extra}time:\n  phenomenon_at: \"{at}\"\n---\n\n본문\n", p.file_stem().unwrap().to_string_lossy()),
    )
    .unwrap();
}

fn tier(ctx: &Ctx, key: &str) -> Option<String> {
    nodes::get(&idx(ctx).graph, key)
        .unwrap()
        .map(|n| n.index_tier)
}

fn fm_str(path: &Path, key: &str) -> Option<String> {
    let t = std::fs::read_to_string(path).ok()?;
    let (f, _) = tting_task_manager_vault::fm::split(&t);
    tting_task_manager_vault::fm::get_str(f.map()?, key)
}

#[tokio::test]
async fn rollup_communities_mirror_feedback() {
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    let app = ctx.app_sqlite().unwrap().clone();
    let vdir = ctx.paths.vault_root().join("work");

    // 1) 시간 롤업: 5일 · 45일 · 200일 · 400일 된 일화 + kg 제외 거울
    episodic(
        &vdir,
        "episodic/task/alex/fresh.md",
        "work_item",
        "최근 작업",
        5,
        "state: in_progress\n",
    );
    episodic(
        &vdir,
        "episodic/task/alex/w.md",
        "work_item",
        "지난달 작업",
        45,
        "state: done\n",
    );
    episodic(
        &vdir,
        "episodic/meeting/m.md",
        "episode",
        "반년 전 회의",
        200,
        "",
    );
    episodic(&vdir, "episodic/run/r.md", "episode", "작년 Run", 400, "");
    episodic(
        &vdir,
        "episodic/candidate/c.md",
        "decision",
        "거울 후보",
        50,
        "kg: false\n",
    );
    let r = tting_task_manager_knowledge::rollup(&ctx).await.unwrap();
    let w = &r["vaults"]["work"];
    assert_eq!(w["summaries"], 3, "{r}");
    assert_eq!(w["marked"], 3);
    assert!(r["sync"].is_object(), "바뀌면 kg sync");
    let wk = std::fs::read_dir(vdir.join("episodic/rollup/week"))
        .unwrap()
        .flatten()
        .next()
        .unwrap()
        .path();
    assert!(
        std::fs::read_to_string(&wk)
            .unwrap()
            .contains("[지난달 작업](../../task/alex/w.md)")
    );
    assert_eq!(
        fm_str(&vdir.join("episodic/task/alex/w.md"), "index_tier").as_deref(),
        Some("warm")
    );
    assert_eq!(
        fm_str(&vdir.join("episodic/meeting/m.md"), "index_tier").as_deref(),
        Some("cold")
    );
    assert!(fm_str(&vdir.join("episodic/task/alex/fresh.md"), "index_tier").is_none());
    assert_eq!(
        tier(&ctx, "work/episodic:task/alex/fresh.md").as_deref(),
        Some("hot")
    );
    assert_eq!(
        tier(&ctx, "work/episodic:task/alex/w.md").as_deref(),
        Some("warm")
    );
    assert_eq!(
        tier(&ctx, "work/episodic:meeting/m.md").as_deref(),
        Some("cold")
    );
    assert_eq!(
        tier(&ctx, "work/episodic:run/r.md").as_deref(),
        Some("cold")
    );
    let wk_key = format!(
        "work/episodic:rollup/week/{}",
        wk.file_name().unwrap().to_string_lossy()
    );
    assert_eq!(
        tier(&ctx, &wk_key).as_deref(),
        Some("hot"),
        "주간 요약은 hot"
    );
    assert_eq!(
        tier(&ctx, "work/episodic:candidate/c.md"),
        None,
        "kg: false 는 kg 밖"
    );
    // 멱등
    let again = tting_task_manager_knowledge::rollup(&ctx).await.unwrap();
    assert_eq!(again["vaults"]["work"]["written"], 0);
    assert_eq!(again["vaults"]["work"]["marked"], 0);
    assert!(again["sync"].is_null());

    // 2) GraphRAG 커뮤니티 요약 (가짜 판정 모델)
    let count = Arc::new(FakeCount(
        json!({"label": "작업 묶음", "summary": "같은 일을 가리키는 작업들과 그 결정."}),
        AtomicUsize::new(0),
    ));
    let j = Judge {
        runner: count.clone(),
        model: String::new(),
        timeout: std::time::Duration::from_secs(60),
        language: String::new(),
    };
    let c = tting_task_manager_knowledge::communities(&ctx, &j)
        .await
        .unwrap();
    let n = c["communities"]["summarized"].as_u64().unwrap();
    assert!(n >= 1, "{c}");
    assert_eq!(count.1.load(Ordering::SeqCst) as u64, n);
    let files: Vec<_> = std::fs::read_dir(vdir.join("knowledge/community"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name() != "index.md")
        .collect();
    assert_eq!(files.len() as u64, n);
    let rep = tting_task_manager_vault::okf::check_vault(
        &vdir,
        "work",
        tting_task_manager_base::time::today_kst(),
    );
    assert!(rep.ok, "{:#?}", rep.errors);
    let g = tting_task_manager_knowledge::queries::graph(&idx(&ctx), &Default::default()).unwrap();
    assert!(!g["communities"].as_array().unwrap().is_empty());
    assert!(
        g["clusters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["summary"] == "같은 일을 가리키는 작업들과 그 결정."),
        "{}",
        g["clusters"]
    );
    assert!(
        g["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["community"].is_string())
    );
    // 구성이 같으면 다시 요약하지 않는다
    let c2 = tting_task_manager_knowledge::communities(&ctx, &j)
        .await
        .unwrap();
    assert_eq!(c2["communities"]["summarized"], 0);
    assert!(c2["communities"]["unchanged"].as_u64().unwrap() >= n);

    // 3) app 상태 거울 (후보 · 충돌 · 끝난 Run) — DB 표는 그대로 정본
    let rem = tting_task_manager_knowledge::remember(
        &ctx,
        &RememberArgs {
            text: "배포는 목요일에 한다".into(),
            kind: Some("decision".into()),
            topic: Some("ops".into()),
            source_url: Some("https://slack.com/x".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    app_exec(&ctx, &format!("INSERT INTO knowledge_checks (id, a, b, verdict, stage, state, reason) VALUES ('chk_t1', 'cand:{}', 'work/knowledge:ops/deploy-rule.md', 'contradict', 3, 'open', '테스트')", rem.id)).await;
    app_exec(&ctx, "INSERT INTO items (id, kind, title, status, source, source_id, workspace) VALUES ('t_run', 'task', '캐시 개선', 'done', 'app', 't_run', 'default')").await;
    let now_ms = Utc::now().timestamp_millis();
    app_exec(&ctx, &format!("INSERT INTO runs (id, task_id, state, summary, pr_url, started_at, updated_at, finished_at) VALUES ('run_t1', 't_run', 'done', 'TTL 을 줄였다', 'https://github.com/x/pull/1', {now_ms}, {now_ms}, {now_ms})")).await;
    let m = tting_task_manager_knowledge::mirror(&ctx).await.unwrap();
    assert_eq!((m.candidates, m.conflicts, m.runs), (1, 1, 1), "{m:?}");
    let cpath = vdir.join(format!("episodic/candidate/{}.md", rem.id.to_lowercase()));
    assert_eq!(fm_str(&cpath, "truth").as_deref(), Some("candidate"));
    assert!(vdir.join("episodic/conflict/chk_t1.md").exists());
    let run_file = walkdir::WalkDir::new(vdir.join("episodic/run"))
        .into_iter()
        .flatten()
        .find(|e| e.file_name() == "run_t1.md")
        .unwrap();
    assert!(
        std::fs::read_to_string(run_file.path())
            .unwrap()
            .contains("TTL 을 줄였다")
    );
    let day = tting_task_manager_base::time::today_kst();
    let scrum = vdir.join(format!("episodic/scrum/{day}-morning.md"));
    assert!(
        std::fs::read_to_string(scrum)
            .unwrap()
            .contains("*Yesterday*"),
        "vault 에 남는 스크럼 머리말은 화면 언어와 상관없이 영어"
    );
    assert_eq!(
        tting_task_manager_knowledge::mirror(&ctx)
            .await
            .unwrap()
            .written,
        0,
        "멱등"
    );
    let s = tting_task_manager_knowledge::run_kg_sync(&ctx, false, false)
        .await
        .unwrap();
    assert_eq!(s.validation_errors, 0, "{s:?}");
    let in_kg: Vec<String> = idx(&ctx)
        .graph
        .read(|c| {
            let mut st = c
                .prepare("SELECT key FROM nodes WHERE key LIKE 'work/episodic:%' ORDER BY key")
                .unwrap();
            let rows = st.query_map([], |r| r.get(0)).unwrap();
            Ok(rows.map(Result::unwrap).collect())
        })
        .unwrap();
    assert!(
        in_kg.iter().any(|k| k.contains("run_t1.md")),
        "Run 일화는 kg 로"
    );
    assert!(
        !in_kg
            .iter()
            .any(|k| k.contains("candidate/") || k.contains("conflict/")),
        "거울은 kg 밖: {in_kg:?}"
    );
    // 확정되면 거울 상태도 바뀐다
    tting_task_manager_knowledge::review(&ctx, &rem.id, "reject")
        .await
        .unwrap();
    tting_task_manager_knowledge::mirror(&ctx).await.unwrap();
    assert_eq!(fm_str(&cpath, "status").as_deref(), Some("deprecated"));

    // 4) 주간 진화 제안 (반려 · 검색 실패) — 자동 적용 없음
    for t in ["오늘 점심 뭐 먹지", "확인 중입니다"] {
        let r = tting_task_manager_knowledge::remember(
            &ctx,
            &RememberArgs {
                text: t.into(),
                kind: Some("decision".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        tting_task_manager_knowledge::review(&ctx, &r.id, "reject")
            .await
            .unwrap();
    }
    tting_task_manager_knowledge::search_log::log(
        &app,
        "cmdk",
        "광고그룹 캐시 정책",
        0,
        &json!([]),
    )
    .await;
    tting_task_manager_knowledge::search_log::log(
        &app,
        "cmdk",
        "광고그룹 캐시 정책",
        0,
        &json!([]),
    )
    .await;
    let schema_before =
        std::fs::read_to_string(repo_root().join("ontology/memory-schema.yaml")).unwrap();
    let fb = tting_task_manager_knowledge::feedback(&ctx).await.unwrap();
    assert!(
        fb.proposals
            .iter()
            .any(|p| p.target == "tbox" && p.title.contains("decision")),
        "{:?}",
        fb.proposals
    );
    assert!(fb.proposals.iter().any(|p| p.title.contains("검색 0건")));
    let text = std::fs::read_to_string(fb.path.as_ref().unwrap()).unwrap();
    assert!(text.contains("광고그룹 캐시 정책") && text.contains("자동 적용하지 않습니다"));
    assert_eq!(
        std::fs::read_to_string(repo_root().join("ontology/memory-schema.yaml")).unwrap(),
        schema_before
    );
    let h = tting_task_manager_knowledge::health(&ctx).await.unwrap();
    assert_eq!(
        h["evolution"]["count"].as_u64().unwrap() as usize,
        fb.proposals.len()
    );

    // 5) 감쇠: 만료된 short 후보는 GC 로 아카이브(deprecated)
    let r = tting_task_manager_knowledge::remember(
        &ctx,
        &RememberArgs {
            text: "오래된 후보".into(),
            kind: Some("fact".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let day_ago = (Utc::now() - Duration::days(1)).timestamp_millis();
    app_exec(
        &ctx,
        &format!(
            "UPDATE knowledge_candidates SET expires_at = {day_ago} WHERE id = '{}'",
            r.id
        ),
    )
    .await;
    assert!(memory::gc(&app).await.unwrap() >= 1);
    let st = app_text(
        &ctx,
        &format!(
            "SELECT status FROM knowledge_candidates WHERE id = '{}'",
            r.id
        ),
    )
    .await;
    assert_eq!(st.as_deref(), Some("deprecated"));

    // 6) 7일 넘게 기다린 후보: Check 칸의 stale 로 따로 오고, 「모두 보관」은 GC 처럼 auto 로 보관한다
    let old = tting_task_manager_knowledge::remember(
        &ctx,
        &RememberArgs {
            text: "사내 위키 백업은 매주 일요일 새벽에 돈다".into(),
            kind: Some("fact".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let eight_days_ago = (Utc::now() - Duration::days(8)).timestamp_millis();
    app_exec(
        &ctx,
        &format!(
            "UPDATE knowledge_candidates SET created_at = {eight_days_ago} WHERE id = '{}'",
            old.id
        ),
    )
    .await;
    let ids = |v: &Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap().to_string())
            .collect()
    };
    let p = memory::pending(&app).await.unwrap();
    assert!(!ids(&p["candidates"]).contains(&old.id));
    assert!(ids(&p["stale"]["candidates"]).contains(&old.id));
    let stale = memory::stale_candidates(&app).await.unwrap();
    assert!(stale >= 1);
    assert_eq!(p["stale"]["count"], json!(stale));
    let archived = tting_task_manager_knowledge::archive_stale(&ctx)
        .await
        .unwrap();
    assert_eq!(archived["archived"], json!(stale));
    assert_eq!(memory::stale_candidates(&app).await.unwrap(), 0);
    let st = app_text(
        &ctx,
        &format!(
            "SELECT status || ' ' || decided_by FROM knowledge_candidates WHERE id = '{}'",
            old.id
        ),
    )
    .await;
    assert_eq!(st.as_deref(), Some("deprecated auto"));
}
