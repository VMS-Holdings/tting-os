//! e2e: 지식이 엔티티에 이어지고(저장한 것 · 이미 있던 것), 엔티티 보기가 그 엔티티의 지식을 종류별로 모은다.

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_knowledge::entity_work::settle;
use tting_task_manager_knowledge::memory::{Judge, RememberArgs};
use tting_task_manager_knowledge::{
    health, link_existing, merge_entities, node, remember, run_kg_sync,
};
use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};
use tting_task_manager_runtime::Ctx;

use common::{app_exec, app_text};

const CONFIG: &str = r#"
language: ko
people:
  - handle: alex
    name: Alex Morgan
    me: true
  - handle: dana
    name: Dana Kim
vaults:
  work:
    title: window
    default: true
workspaces:
  - name: acme
    projects:
      - name: ads-billing
knowledge:
  link_existing: true
"#;

const EXPORTER_TIME: &str = "---\ntype: rule\nid: rule-exporter-time\nurn_id: unv:rule:aaaaaaaa0001\ntitle: 내보내기 시각\ntime:\n  phenomenon_at: \"2026-11-02T09:00:00+09:00\"\n---\n\n리포트 내보내기는 매일 09:00 에 돈다.\n";
const PII: &str = "---\ntype: policy\nid: policy-pii\nurn_id: unv:policy:aaaaaaaa0002\ntitle: 청구서 표의 개인정보 보관\ntime:\n  phenomenon_at: \"2026-11-03T09:00:00+09:00\"\n---\n\ninvoice_daily 의 개인정보는 30일 뒤 지운다.\n";
const CSV: &str = "---\ntype: fact\nid: fact-format-old\nurn_id: unv:fact:aaaaaaaa0003\ntitle: 내보내기 형식\nstatus: deprecated\nrank: deprecated\ntime:\n  phenomenon_at: \"2026-11-01T09:00:00+09:00\"\n---\n\n내보내기는 CSV 로 낸다.\n";
const PARQUET: &str = "---\ntype: fact\nid: fact-format\nurn_id: unv:fact:aaaaaaaa0004\ntitle: 내보내기 형식\ntime:\n  phenomenon_at: \"2026-11-05T09:00:00+09:00\"\nchange:\n  what: CSV 에서 Parquet 으로\n  why: 파일이 너무 커져서\nrelations:\n- rel: supersedes\n  to: unv:fact:aaaaaaaa0003\n---\n\n내보내기는 Parquet 으로 낸다.\n";

/// 스키마를 보고 답하는 가짜 모델: 글에 나온 엔티티 · 같은 것인지 · 무엇에 관한 것인지.
struct Fake;

fn mentions(title: &str) -> Value {
    match title {
        "내보내기 시각" => {
            json!([{"type": "system", "name": "리포트 내보내기", "what": "일일 리포트를 내보낸다"}])
        }
        "내보내기 형식" => json!([{"type": "system", "name": "Report exporter"}]),
        "청구서 표의 개인정보 보관" => {
            json!([{"type": "dataset", "name": "invoice_daily"}, {"type": "system", "name": "TNG-5647"}])
        }
        _ => json!([]),
    }
}

#[async_trait]
impl JsonModel for Fake {
    async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
        let input: Value = serde_json::from_str(c.input).unwrap();
        let schema = c.schema.to_string();
        let value = if schema.contains("effect") {
            json!({"reasoning": "값이 바뀌었다", "effect": "overturns", "now": input["evidence"]["text"],
                   "what": "형식을 바꿈", "why": null, "title": null})
        } else if schema.contains("relevance") {
            let n = input["items"].as_array().unwrap().len();
            json!({"items": (0..n).map(|i| json!({"i": i, "relevance": "work"})).collect::<Vec<_>>()})
        } else if schema.contains("verdict") {
            let items: Vec<Value> = input["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|it| json!({"i": it["i"], "verdict": "same", "candidate": 0, "confidence": 0.9}))
                .collect();
            json!({"items": items})
        } else if schema.contains("applies_to") {
            let items: Vec<Value> = input["statements"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| {
                    let es = s["entities"].as_array().unwrap();
                    let project: Vec<&Value> = es
                        .iter()
                        .filter(|e| e["type"] == "project")
                        .map(|e| &e["e"])
                        .collect();
                    json!({"i": s["i"], "about": [es[0]["e"]], "applies_to": project})
                })
                .collect();
            json!({"items": items})
        } else {
            assert!(c.system.contains("Korean"), "글은 앱 언어로: {}", c.system);
            let items: Vec<Value> = input["statements"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| json!({"i": s["i"], "entities": mentions(s["title"].as_str().unwrap())}))
                .collect();
            json!({"items": items})
        };
        Ok(ModelOutput {
            value,
            cost_usd: 0.0,
            engine: Engine::Claude,
        })
    }
}

fn judge() -> Judge {
    Judge {
        runner: Arc::new(Fake),
        model: String::new(),
        timeout: std::time::Duration::from_secs(60),
        language: String::new(),
    }
}

fn put(ctx: &Ctx, rel: &str, text: &str) {
    let p = ctx.paths.vault_root().join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn file(ctx: &Ctx, rel: &str) -> String {
    std::fs::read_to_string(ctx.paths.vault_root().join(rel)).unwrap()
}

fn urn_in(text: &str) -> String {
    let line = text.lines().find(|l| l.starts_with("urn_id:")).unwrap();
    line.trim_start_matches("urn_id:").trim().to_string()
}

#[tokio::test]
async fn existing_knowledge_is_linked_and_the_entity_shows_it_by_kind() {
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    put(
        &ctx,
        "work/knowledge/ads-billing/rule-exporter-time.md",
        EXPORTER_TIME,
    );
    put(&ctx, "work/knowledge/ads-billing/policy-pii.md", PII);
    put(&ctx, "work/knowledge/ads-billing/fact-format-old.md", CSV);
    put(&ctx, "work/knowledge/ads-billing/fact-format.md", PARQUET);
    run_kg_sync(&ctx, true, false).await.unwrap();

    let j = judge();
    let rep = link_existing(&ctx, &j, 50).await.unwrap();
    assert_eq!((rep.linked, rep.created, rep.aliased), (3, 3, 0), "{rep:?}");
    assert!(
        rep.unlinked >= 4,
        "엔티티가 나오지 않은 지식은 이어지지 않은 채 남는다: {rep:?}"
    );
    assert_eq!(
        link_existing(&ctx, &j, 50).await.unwrap().statements,
        0,
        "본 것은 다시 보지 않는다"
    );

    let exporter = file(&ctx, "work/knowledge/entities/system-리포트-내보내기.md");
    let (exporter_urn, project_urn) = (
        urn_in(&exporter),
        urn_in(&file(
            &ctx,
            "work/knowledge/ads-billing/project-ads-billing.md",
        )),
    );
    assert!(
        exporter.contains("description: 일일 리포트를 내보낸다"),
        "{exporter}"
    );
    let rule = file(&ctx, "work/knowledge/ads-billing/rule-exporter-time.md");
    assert!(
        rule.contains(&format!("- rel: about\n  to: {exporter_urn}"))
            && rule.contains(&format!("- rel: applies_to\n  to: {project_urn}"))
            && rule.ends_with("---\n\n리포트 내보내기는 매일 09:00 에 돈다.\n"),
        "{rule}"
    );
    assert!(!file(&ctx, "work/knowledge/ads-billing/policy-pii.md").contains("TNG-5647"));
    assert!(
        !ctx.paths
            .vault_root()
            .join("work/knowledge/entities/system-tng-5647.md")
            .exists(),
        "티켓 번호는 엔티티가 아니다"
    );

    // 영어 이름으로 따로 생긴 엔티티를 견줘 같은 것으로 합친다
    let other_urn = urn_in(&file(
        &ctx,
        "work/knowledge/entities/system-report-exporter.md",
    ));
    assert_ne!(other_urn, exporter_urn);
    put(
        &ctx,
        "work/knowledge/entities/system-report-exporter-service.md",
        "---\ntype: system\nid: system-report-exporter-service\nurn_id: unv:system:bbbbbbbb0001\ntitle: Report exporter service\n---\n\n# Report exporter service\n",
    );
    assert_eq!(merge_entities(&ctx, &j).await.unwrap(), 1);
    let merged = file(
        &ctx,
        "work/knowledge/entities/system-report-exporter-service.md",
    );
    assert!(
        merged.contains("status: deprecated") && merged.contains("rel: duplicate_of"),
        "{merged}"
    );
    let kept = file(&ctx, "work/knowledge/entities/system-report-exporter.md");
    assert!(kept.contains("- Report exporter service"), "{kept}");
    assert_eq!(
        merge_entities(&ctx, &j).await.unwrap(),
        0,
        "뜻이 가깝지 않은 한국어 이름은 견주지 않는다"
    );

    // 한국어 이름은 사람이 별칭으로 적어 합친 것으로 친다: 영어 엔티티의 지식을 한국어 엔티티로 옮겨 본다
    let format =
        file(&ctx, "work/knowledge/ads-billing/fact-format.md").replace(&other_urn, &exporter_urn);
    put(&ctx, "work/knowledge/ads-billing/fact-format.md", &format);
    run_kg_sync(&ctx, false, true).await.unwrap();

    let key = "work/knowledge:entities/system-리포트-내보내기.md";
    let v = node(&ctx, key).await.unwrap();
    assert_eq!(v["node"]["entity"], true);
    assert_eq!(v["node"]["now"], "일일 리포트를 내보낸다");
    let kinds: Vec<(&str, usize)> = v["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["kind"].as_str().unwrap(),
                s["items"].as_array().unwrap().len(),
            )
        })
        .collect();
    assert_eq!(kinds, vec![("rule", 1), ("fact", 1)], "{}", v["statements"]);
    let fact = &v["statements"][1]["items"][0];
    assert_eq!(fact["text"], "내보내기는 Parquet 으로 낸다.");
    assert_eq!(fact["role"], "about");
    let changes = v["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert_eq!(changes[0]["title"], "내보내기 형식");
    assert_eq!(changes[0]["what"], "CSV 에서 Parquet 으로");
    assert_eq!(changes[0]["why"], "파일이 너무 커져서");

    let project = node(&ctx, "work/knowledge:ads-billing/project-ads-billing.md")
        .await
        .unwrap();
    let kinds: Vec<&str> = project["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        vec!["policy", "rule", "fact"],
        "정책 · 규칙 · 결정 · 사실 순: {}",
        project["statements"]
    );
    assert_eq!(project["statements"][0]["items"][0]["role"], "applies_to");

    // 팀 기억을 엔티티의 다른 이름으로 물어도 그 엔티티에 이어진 지식이 나온다
    let memory = tting_task_manager_knowledge::team_memory(
        &ctx,
        &tting_task_manager_knowledge::queries::TeamMemoryArgs {
            topic: Some("Report exporter service".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let titles = memory.to_string();
    assert!(!titles.contains("내보내기 시각"), "{titles}");
    let memory = tting_task_manager_knowledge::team_memory(
        &ctx,
        &tting_task_manager_knowledge::queries::TeamMemoryArgs {
            topic: Some("리포트 내보내기".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(memory.to_string().contains("내보내기 시각"), "{memory}");

    let h = health(&ctx).await.unwrap();
    let e = &h["entities"];
    assert_eq!(e["by_type"]["system"], 2, "{e}");
    assert_eq!(e["by_type"]["dataset"], 1);
    assert_eq!(e["link_existing"], true);
    assert_eq!(
        e["claims"].as_u64().unwrap() - e["unlinked_claims"].as_u64().unwrap(),
        3,
        "{e}"
    );
}

#[tokio::test]
async fn saved_knowledge_gets_its_entities_and_people() {
    use tting_task_manager_store::people::{SeenAccount, person_seen};
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    put(
        &ctx,
        "work/knowledge/ads-billing/rule-exporter-time.md",
        EXPORTER_TIME,
    );
    run_kg_sync(&ctx, false, false).await.unwrap();
    // 명부에는 없지만 수집 자료에서 본 사람
    let robin = SeenAccount {
        source: "slack".into(),
        account_id: "U7".into(),
        name: Some("Robin Park".into()),
        ..Default::default()
    };
    person_seen(ctx.memory_sqlite().unwrap(), robin)
        .await
        .unwrap()
        .unwrap();
    let r = remember(
        &ctx,
        &RememberArgs {
            text: "내보내기 재시도\n내보내기는 실패하면 세 번까지 다시 돈다.".into(),
            kind: Some("rule".into()),
            topic: Some("ads-billing".into()),
            relations: Some(json!([
                {"rel": "mentions", "to": "system:Report exporter", "what": "일일 리포트를 내보낸다"},
                {"rel": "mentions", "to": "dataset:invoice_daily"},
                {"rel": "mentions", "to": "person:Dana Kim"},
                {"rel": "decided_by", "to": "alex"},
                {"rel": "requested_by", "to": "Robin Park"},
                {"rel": "requested_by", "to": "Nobody Known"},
            ])),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let relations = app_text(&ctx, "SELECT relations FROM knowledge_candidates")
        .await
        .unwrap();
    assert!(
        relations.contains("\"to\":\"?system:Report exporter\""),
        "{relations}"
    );
    app_exec(
        &ctx,
        &format!(
            "UPDATE knowledge_candidates SET status = 'confirmed', file_path = 'knowledge/ads-billing/rule-exporter-time.md' WHERE id = '{}'",
            r.id
        ),
    )
    .await;

    let rep = settle(&ctx, &judge(), 10).await.unwrap();
    assert_eq!(
        (rep.statements, rep.linked, rep.created, rep.dropped),
        (1, 1, 1, 0),
        "{rep:?}"
    );
    let rule = file(&ctx, "work/knowledge/ads-billing/rule-exporter-time.md");
    let exporter = urn_in(&file(
        &ctx,
        "work/knowledge/entities/system-report-exporter.md",
    ));
    let robin = urn_in(&file(&ctx, "work/knowledge/entities/person-robin-park.md"));
    assert!(
        rule.contains(&format!("- rel: about\n  to: {exporter}")),
        "{rule}"
    );
    assert!(
        rule.contains(&format!("- rel: requested_by\n  to: {robin}")),
        "수집 자료에서 본 사람은 지식이 가리킬 때 파일이 생긴다: {rule}"
    );
    assert!(
        !rule.contains("Nobody Known") && !rule.contains('?'),
        "사전에 없는 사람은 잇지 않는다: {rule}"
    );
    let root = ctx.paths.vault_root();
    assert!(
        !root
            .join("work/knowledge/entities/dataset-invoice-daily.md")
            .exists()
            && !root.join("work/user/dana/profile.md").exists(),
        "지식이 고르지 않고 스쳐 나온 이름은 엔티티 파일이 되지 않는다"
    );
    assert!(!rule.contains("rel: mentions"), "{rule}");
    let relations = app_text(&ctx, "SELECT relations FROM knowledge_candidates")
        .await
        .unwrap();
    assert!(
        !relations.contains("\"to\":\"?") && relations.contains(&exporter),
        "{relations}"
    );
    assert_eq!(settle(&ctx, &judge(), 10).await.unwrap().statements, 0);
}

#[tokio::test]
async fn accounts_of_the_same_person_are_merged_into_one_node() {
    use tting_task_manager_knowledge::entity_work::merge_people;
    use tting_task_manager_store::items;
    use tting_task_manager_store::people::{SeenAccount, person_seen};
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    let mem = ctx.memory_sqlite().unwrap();
    items::seed_roster(mem, &ctx.config().people).await.unwrap();
    let github = || SeenAccount {
        source: "github".into(),
        account_id: "dana-k".into(),
        handle: Some("dana-k".into()),
        ..Default::default()
    };
    let seen = person_seen(mem, github()).await.unwrap().unwrap();
    let dana = items::person_by_handle(mem, "dana").await.unwrap().unwrap();
    assert_ne!(seen, dana);
    assert_eq!(merge_people(&ctx, &judge(), 10).await.unwrap(), 1);
    assert_eq!(
        person_seen(mem, github()).await.unwrap(),
        Some(dana),
        "계정이 명부 사람으로 옮겨 간다"
    );
    assert_eq!(merge_people(&ctx, &judge(), 10).await.unwrap(), 0);
}

/// 수집 자료에서 뽑은 후보가 저장될 때: 파일에는 가르지 않은 이름이 남지 않고, 저장한 그 회차에 엔티티에 이어진다.
#[tokio::test]
async fn a_saved_candidate_is_linked_in_the_same_round() {
    use tting_task_manager_knowledge::memory::sort_relevance;
    use tting_task_manager_knowledge::{relevance_system, save_ready_with};
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    run_kg_sync(&ctx, false, false).await.unwrap();
    remember(
        &ctx,
        &RememberArgs {
            text: "내보내기 재시도\n내보내기는 실패하면 세 번까지 다시 돈다.".into(),
            kind: Some("policy".into()),
            topic: Some("ads-billing".into()),
            origin: Some("enrich".into()),
            source_ref: Some("memory:M1".into()),
            relations: Some(json!([
                {"rel": "mentions", "to": "system:Report exporter", "what": "일일 리포트를 내보낸다"},
                {"rel": "requested_by", "to": "Robin Park"},
            ])),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let j = judge();
    let app = ctx.app_sqlite().unwrap();
    sort_relevance(
        app,
        &ctx.paths.runtime_dir(),
        &j,
        &relevance_system(&ctx).unwrap(),
        20,
    )
    .await
    .unwrap();
    assert_eq!(save_ready_with(&ctx, &j, 20).await.unwrap(), 1);
    let path = app_text(&ctx, "SELECT file_path FROM knowledge_candidates")
        .await
        .unwrap();
    let saved = file(&ctx, &format!("work/{path}"));
    let exporter = urn_in(&file(
        &ctx,
        "work/knowledge/entities/system-report-exporter.md",
    ));
    assert!(saved.starts_with("---\ntype: policy\n"), "{saved}");
    assert!(
        saved.contains(&format!("- rel: about\n  to: {exporter}")),
        "{saved}"
    );
    assert!(!saved.contains('?') && !saved.contains("Robin"), "{saved}");
    let v = node(&ctx, "work/knowledge:entities/system-report-exporter.md")
        .await
        .unwrap();
    assert_eq!(v["statements"][0]["kind"], "policy");
    assert_eq!(v["statements"][0]["items"][0]["title"], "내보내기 재시도");
    assert_eq!(v["unsettled"], json!([]));
}

/// 같은 대상인지를 엔티티로 가른다: 도메인이 엔티티의 다른 이름이어도, 도메인이 달라도 그 엔티티에 관한 것이면
/// 속성이 같을 때 같은 대상이다. 속성이 다르면 엔티티가 같아도 잇지 않는다.
#[tokio::test]
async fn the_same_entity_and_attribute_is_one_target() {
    use tting_task_manager_knowledge::memory::sort_relevance;
    use tting_task_manager_knowledge::{relevance_system, save_ready_with};
    let (t, _job) = common::fixture(CONFIG).await;
    let ctx = t.ctx.clone();
    let exporter = "unv:system:eeeeeeee0001";
    put(
        &ctx,
        "work/knowledge/entities/system-report-exporter.md",
        &format!(
            "---\ntype: system\nid: system-report-exporter\nurn_id: {exporter}\ntitle: Report exporter\naliases:\n- Exporter\n- 리포트 내보내기\n---\n\n# Report exporter\n"
        ),
    );
    let statement = |typ: &str,
                     id: &str,
                     title: &str,
                     key: &str,
                     day: u32,
                     body: &str,
                     about: bool| {
        let relations = if about {
            format!("relations:\n- rel: about\n  to: {exporter}\n")
        } else {
            String::new()
        };
        format!(
            "---\ntype: {typ}\nid: {id}\nurn_id: unv:{typ}:{id:0>12}\ntitle: {title}\nfact_key: {key}\ntime:\n  phenomenon_at: \"2026-11-{day:02}T09:00:00+09:00\"\n{relations}---\n\n{body}\n"
        )
    };
    let dir = "work/knowledge/ads-billing";
    put(
        &ctx,
        &format!("{dir}/format.md"),
        &statement(
            "decision",
            "a1",
            "내보내기 파일 형식",
            "exporter:file.format",
            1,
            "내보내기는 CSV 로 낸다.",
            false,
        ),
    );
    put(
        &ctx,
        &format!("{dir}/copy.md"),
        &statement(
            "proposal",
            "b1",
            "재무팀용 사본 검토",
            "billing:csv.copy",
            2,
            "재무팀용 CSV 사본을 따로 둘지 검토 중이다.",
            true,
        ),
    );
    put(
        &ctx,
        &format!("{dir}/xlsx.md"),
        &statement(
            "proposal",
            "b2",
            "엑셀 사본 검토",
            "billing:xlsx.copy",
            2,
            "엑셀 사본도 둘지 검토 중이다.",
            true,
        ),
    );
    run_kg_sync(&ctx, false, false).await.unwrap();

    let decide = |text: &str, key: &str| RememberArgs {
        text: text.into(),
        kind: Some("decision".into()),
        topic: Some("ads-billing".into()),
        origin: Some("enrich".into()),
        fact_key: Some(key.into()),
        phenomenon_at: Some("2026-11-10T09:00:00+09:00".into()),
        ..Default::default()
    };
    let r = remember(
        &ctx,
        &decide(
            "출력 형식 변경\n내보내기는 Parquet 으로 낸다.",
            "exporter:file.format",
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        r.stage1,
        vec!["supersede:work/knowledge:ads-billing/format.md"],
        "옛 키의 다른 이름으로도 같은 대상을 찾는다"
    );
    remember(
        &ctx,
        &decide(
            "CSV 사본을 두지 않음\n재무팀용 CSV 사본은 따로 두지 않는다.",
            "report-exporter:csv.copy",
        ),
    )
    .await
    .unwrap();
    let keys = app_text(&ctx, "SELECT json_group_array(fact_key) FROM (SELECT fact_key FROM knowledge_candidates ORDER BY created_at, rowid)").await.unwrap();
    assert_eq!(
        keys, r#"["report-exporter:file.format","report-exporter:csv.copy"]"#,
        "도메인은 엔티티의 정본 이름으로 맞춘다"
    );

    let j = judge();
    let app = ctx.app_sqlite().unwrap();
    sort_relevance(
        app,
        &ctx.paths.runtime_dir(),
        &j,
        &relevance_system(&ctx).unwrap(),
        20,
    )
    .await
    .unwrap();
    assert_eq!(save_ready_with(&ctx, &j, 20).await.unwrap(), 2);
    let gone = |rel: &str| file(&ctx, &format!("{dir}/{rel}")).contains("status: deprecated");
    assert!(
        gone("format.md"),
        "같은 엔티티 · 같은 속성의 앞선 결정은 대체된다"
    );
    assert!(
        gone("copy.md"),
        "도메인이 달라도 그 엔티티에 관한 제안은 같은 속성의 결정이 닫는다"
    );
    assert!(
        !gone("xlsx.md"),
        "속성이 다르면 엔티티가 같아도 닫지 않는다"
    );
}
