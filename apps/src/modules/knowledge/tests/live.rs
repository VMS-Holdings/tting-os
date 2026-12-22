//! 실환경 확인 (기본은 건너뜀).
//! - `TTING_TASK_MANAGER_LIVE_EMBED_URL=<라우터 /v1/embeddings 주소>`: 그 라우터로 fixture vault → kg sync → 임베딩 →
//!   시맨틱 검색 → CQ-1 벡터 채널.
//! - `TTING_TASK_MANAGER_LIVE_MODEL=1`: `claude-haiku-5-5` 로 2단 충돌 판정 1회 + 커뮤니티 요약 1회 + 업무 소식 가르기 1회.
//!
mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use tting_task_manager_base::AppResult;
use tting_task_manager_knowledge::memory::{Judge, RememberArgs};
use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};
use tting_task_manager_search::fetch::QualCtx;

use common::{app_i64, idx};

#[tokio::test]
async fn live_router_embedding_end_to_end() {
    let Ok(router_url) = std::env::var("TTING_TASK_MANAGER_LIVE_EMBED_URL") else {
        return;
    };
    let config = format!(
        "people:\n  - {{handle: alex, me: true}}\nvaults:\n  work: {{title: window, default: true}}\n  home: {{title: 개인, personal: true}}\nembeddings:\n  router_url: {router_url}\n"
    );
    let cfg = tting_task_manager_config::parse(&config).unwrap();
    let (t, _job) = common::fixture_with(
        &config,
        tting_task_manager_knowledge::embed::for_index(&cfg.embeddings),
    )
    .await;
    let ctx = t.ctx.clone();
    let t = std::time::Instant::now();
    let rep = tting_task_manager_knowledge::run_kg_sync(&ctx, true, false)
        .await
        .unwrap();
    let emb = rep.embed.clone().unwrap();
    eprintln!(
        "[live-embed] sync concepts={} embed={:?} in {:.1}s",
        rep.concepts,
        emb,
        t.elapsed().as_secs_f64()
    );
    assert!(emb.model.is_some());
    assert!(emb.embedded > 0 && emb.missed == 0);
    assert!(!idx(&ctx).vectors.is_empty());
    // 시맨틱 검색: 낱말이 겹치지 않는 질의도 의미로 찾는다
    for q in [
        "운영 환경에서 검색은 어떤 방식이야",
        "개인 금고 글 검색 제외 결정",
    ] {
        let t = std::time::Instant::now();
        let out = tting_task_manager_knowledge::hybrid_search(
            &ctx,
            &tting_task_manager_knowledge::SearchReq {
                q: q.into(),
                limit: 5,
                semantic: true,
                audience: "personal".into(),
                ctx: QualCtx::default(),
                surface: "eval",
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let top: Vec<String> = out
            .items
            .iter()
            .take(3)
            .map(|s| format!("{} [{}]", s.candidate.title, s.channels.join("+")))
            .collect();
        eprintln!(
            "[live-embed] q={q:?} semantic={} {:.0}ms top={top:?}",
            out.semantic,
            t.elapsed().as_secs_f64() * 1000.0
        );
        assert!(out.semantic);
        assert!(out.items.iter().any(|s| s.channels.contains(&"semantic")));
    }
    // CQ-1 + 벡터 채널
    let d = tting_task_manager_knowledge::cq1::WorkDraft {
        title: "광고그룹 캐시 성능 개선 작업".into(),
        ..Default::default()
    };
    let t = std::time::Instant::now();
    let r = tting_task_manager_knowledge::check_duplicate(&ctx, &d, "personal")
        .await
        .unwrap();
    eprintln!(
        "[live-embed] CQ-1 {:.0}ms semantic={} verdict={:?} needs_llm={} top={:?}",
        t.elapsed().as_secs_f64() * 1000.0,
        r.semantic,
        r.verdict,
        r.needs_llm_judge,
        r.matches
            .iter()
            .take(3)
            .map(|m| (
                m.title.clone(),
                m.score,
                m.channels.get("semantic").copied()
            ))
            .collect::<Vec<_>>()
    );
    assert!(r.semantic, "실시간 임베딩이 붙어야 한다");
    assert!(
        r.matches
            .iter()
            .any(|m| m.channels.contains_key("semantic"))
    );
    // 모호 구간이면 4지선다 토너먼트 (실제 모델은 TTING_TASK_MANAGER_LIVE_MODEL=1 일 때만)
    if r.needs_llm_judge
        && std::env::var("TTING_TASK_MANAGER_LIVE_MODEL")
            .ok()
            .as_deref()
            == Some("1")
    {
        let live = Arc::new(Live {
            cost: Mutex::new(0.0),
            calls: Mutex::new(0),
        });
        let j = Judge {
            runner: live.clone(),
            model: "claude-haiku-5-5".into(),
            timeout: Duration::from_secs(180),
            language: String::new(),
        };
        let sys = ctx
            .skills
            .get()
            .require_section(tting_task_manager_knowledge::dupjudge::SKILL, "system")
            .unwrap()
            .to_string();
        let t = std::time::Instant::now();
        let jd = tting_task_manager_knowledge::dupjudge::tournament(
            &j,
            &sys,
            &d,
            r,
            Duration::from_secs(60),
        )
        .await;
        eprintln!(
            "[live-model] CQ-1 tournament {:.1}s judged={} verdict={:?} relation={:?} champion={:?} conf={:?} reason={:?} cost_usd={:.5}",
            t.elapsed().as_secs_f64(),
            jd.judged,
            jd.verdict,
            jd.relation,
            jd.champion.as_ref().map(|m| &m.title),
            jd.confidence,
            jd.reason,
            live.cost.lock().unwrap()
        );
        assert!(jd.judged, "{:?}", jd.error);
    }
}

/// 실제 모델 호출 + 비용 기록.
struct Live {
    cost: Mutex<f64>,
    calls: Mutex<usize>,
}

#[async_trait]
impl JsonModel for Live {
    async fn run(&self, call: ModelCall<'_>) -> AppResult<ModelOutput> {
        let out = tting_task_manager_model::run_json(call).await?;
        *self.cost.lock().unwrap() += out.cost_usd;
        *self.calls.lock().unwrap() += 1;
        Ok(out)
    }
}

#[tokio::test]
async fn live_haiku_conflict_gate_and_community() {
    if std::env::var("TTING_TASK_MANAGER_LIVE_MODEL")
        .ok()
        .as_deref()
        != Some("1")
    {
        return;
    }
    let (t, _job) = common::fixture(
        "people:\n  - {handle: alex, me: true}\nvaults:\n  work: {title: window, default: true}\n  home: {title: 개인, personal: true}\nknowledge:\n  community: {max_summaries: 1}\n",
    )
    .await;
    let ctx = t.ctx.clone();
    let app = ctx.app_sqlite().unwrap().clone();
    tting_task_manager_knowledge::run_kg_sync(&ctx, false, false)
        .await
        .unwrap();
    let live = Arc::new(Live {
        cost: Mutex::new(0.0),
        calls: Mutex::new(0),
    });
    let j = Judge {
        runner: live.clone(),
        model: "claude-haiku-5-5".into(),
        timeout: Duration::from_secs(180),
        language: String::new(),
    };

    // 2단 충돌 판정: 확정 결정과 반대되는 후보
    let r = tting_task_manager_knowledge::remember(
        &ctx,
        &RememberArgs {
            text: "⌘K Search 개인 vault 포함".into(),
            kind: Some("decision".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let pending = app_i64(
        &ctx,
        &format!(
            "SELECT count(*) FROM knowledge_checks WHERE a = 'cand:{}' AND stage = 2 AND verdict = 'pending'",
            r.id
        ),
    )
    .await;
    assert!(pending >= 1, "2단 의심 쌍이 있어야 한다");
    let sys = tting_task_manager_knowledge::conflict_system(&ctx).unwrap();
    let n = tting_task_manager_knowledge::memory::judge_pending(
        &app,
        &idx(&ctx),
        &ctx.paths.vault_root(),
        &ctx.paths.runtime_dir(),
        &j,
        &sys,
        1,
    )
    .await
    .unwrap();
    assert_eq!(n, 1);
    let cand = format!("cand:{}", r.id);
    let (v, stage, conf, reason): (String, i64, Option<f64>, Option<String>) = app
        .read(move |c| {
            Ok(c.query_row(
                "SELECT verdict, stage, confidence, reason FROM knowledge_checks WHERE a = ?1 AND verdict <> 'pending' ORDER BY created_at LIMIT 1",
                [cand],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap())
        })
        .await
        .unwrap();
    eprintln!(
        "[live-model] conflict gate: verdict={v} stage={stage} confidence={conf:?} reason={reason:?}"
    );
    assert!(
        [
            "contradict",
            "supersede",
            "duplicate",
            "scoped_coexist",
            "unrelated"
        ]
        .contains(&v.as_str())
    );

    // 커뮤니티 요약 1건
    let c = tting_task_manager_knowledge::communities(&ctx, &j)
        .await
        .unwrap();
    eprintln!("[live-model] communities: {}", c["communities"]);
    let f = std::fs::read_dir(ctx.paths.vault_root().join("work/knowledge/community"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name() != "index.md")
        .unwrap();
    let text = std::fs::read_to_string(f.path()).unwrap();
    eprintln!(
        "[live-model] community file:\n{}",
        text.lines()
            .filter(|l| l.starts_with("title:")
                || l.starts_with("description:")
                || l.starts_with("  size:"))
            .take(4)
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(c["communities"]["summarized"], 1);
    eprintln!(
        "[live-model] calls={} cost_usd={:.5}",
        live.calls.lock().unwrap(),
        live.cost.lock().unwrap()
    );
}

/// 내장 지침으로 실제 모델이 업무 소식 · 회사생활 규율 · 업무 밖 소식을 가르는지.
#[tokio::test]
async fn live_haiku_sorts_work_news() {
    if std::env::var("TTING_TASK_MANAGER_LIVE_MODEL")
        .ok()
        .as_deref()
        != Some("1")
    {
        return;
    }
    let (t, _job) = common::fixture(
        "people:\n  - {handle: alex, me: true}\nvaults:\n  work: {title: window, default: true}\n",
    )
    .await;
    let ctx = t.ctx.clone();
    let app = ctx.app_sqlite().unwrap().clone();
    let news = [
        (
            "decision",
            "결제는 서비스마다 붙이는 별도 모듈로 간다",
            "work",
        ),
        ("rule", "prod 배포는 화요일 오전에만 한다", "work"),
        (
            "rule",
            "체험판은 마케팅 링크로 들어온 사람만 쓸 수 있다",
            "work",
        ),
        (
            "fact",
            "공개 API 는 SSE 연결을 최대 900초 동안 열어 둔다",
            "work",
        ),
        (
            "rule",
            "출근하면 근태 스레드에 오늘 할 일을 올린다",
            "company_life",
        ),
        ("rule", "연차는 사흘 전까지 팀장에게 알린다", "company_life"),
        (
            "policy",
            "법인카드 식대는 한 사람에 1만 5천 원까지다",
            "company_life",
        ),
        (
            "decision",
            "금요일 저녁 회식은 삼겹살집으로 정했다",
            "off_work",
        ),
        (
            "fact",
            "거래소가 한 코인의 거래 지원을 다음 주에 끝낸다는 뉴스가 돌았다",
            "off_work",
        ),
    ];
    let mut ids = Vec::new();
    for (kind, text, _) in news {
        let r = tting_task_manager_knowledge::remember(
            &ctx,
            &RememberArgs {
                text: text.into(),
                kind: Some(kind.into()),
                origin: Some("enrich".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        ids.push(r.id);
    }
    let live = Arc::new(Live {
        cost: Mutex::new(0.0),
        calls: Mutex::new(0),
    });
    let j = Judge {
        runner: live.clone(),
        model: "claude-haiku-5-5".into(),
        timeout: Duration::from_secs(180),
        language: String::new(),
    };
    let sys = tting_task_manager_knowledge::relevance_system(&ctx).unwrap();
    let n = tting_task_manager_knowledge::memory::sort_relevance(
        &app,
        &ctx.paths.runtime_dir(),
        &j,
        &sys,
        20,
    )
    .await
    .unwrap();
    assert_eq!(n, news.len());
    for ((_, text, want), id) in news.iter().zip(&ids) {
        let c = tting_task_manager_knowledge::memory::get_candidate(&app, id)
            .await
            .unwrap();
        eprintln!("[live-model] relevance: {} → {} ({text})", want, c.status);
        assert_eq!(c.status == "candidate", *want == "work", "{text}");
    }
    eprintln!(
        "[live-model] calls={} cost_usd={:.5}",
        live.calls.lock().unwrap(),
        live.cost.lock().unwrap()
    );
}

/// 실제 모델: 업무 영역의 정책 · 규정과 일정(개인정보 처리 기준, 보안 인증 심사 일정, 인프라 점검 공지, 기술 전사 모임 일정)은
/// 업무로 남기고, 동료의 개인 여행 · 교육 지원 신청 절차는 버린다. 지어낸 예시다.
#[tokio::test]
async fn live_haiku_keeps_work_domain_policies_and_schedules() {
    if std::env::var("TTING_TASK_MANAGER_LIVE_MODEL")
        .ok()
        .as_deref()
        != Some("1")
    {
        return;
    }
    let (t, _job) = common::fixture(
        "people:\n  - {handle: alex, me: true}\nvaults:\n  work: {title: window, default: true}\n",
    )
    .await;
    let ctx = t.ctx.clone();
    let app = ctx.app_sqlite().unwrap().clone();
    let news = [
        ("fact", "동료가 다음 주에 가족 여행을 떠난다", false),
        (
            "rule",
            "교육 지원은 강의와 가격을 적어 담당자에게 신청하면 승인된다",
            false,
        ),
        (
            "fact",
            "기술 전사 모임은 12월 마지막 주 목요일 오후 4시에 열린다",
            true,
        ),
        (
            "fact",
            "메시지 큐 클러스터 정기 점검은 12월 30일 02:00~04:00 이고 그동안 배포를 멈춘다",
            true,
        ),
        (
            "policy",
            "고객 개인정보는 수집한 날부터 1년이 지나면 파기한다",
            true,
        ),
        ("fact", "보안 인증 심사는 3월 둘째 주에 받는다", true),
    ];
    let mut ids = Vec::new();
    for (kind, text, _) in news {
        let r = tting_task_manager_knowledge::remember(
            &ctx,
            &RememberArgs {
                text: text.into(),
                kind: Some(kind.into()),
                origin: Some("enrich".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        ids.push(r.id);
    }
    let live = Arc::new(Live {
        cost: Mutex::new(0.0),
        calls: Mutex::new(0),
    });
    let j = Judge {
        runner: live.clone(),
        model: "claude-haiku-5-5".into(),
        timeout: Duration::from_secs(180),
        language: String::new(),
    };
    let sys = tting_task_manager_knowledge::relevance_system(&ctx).unwrap();
    let n = tting_task_manager_knowledge::memory::sort_relevance(
        &app,
        &ctx.paths.runtime_dir(),
        &j,
        &sys,
        20,
    )
    .await
    .unwrap();
    assert_eq!(n, news.len());
    for ((_, text, work), id) in news.iter().zip(&ids) {
        let c = tting_task_manager_knowledge::memory::get_candidate(&app, id)
            .await
            .unwrap();
        eprintln!(
            "[live-model] relevance: work={work} → {} ({text})",
            c.status
        );
        assert_eq!(c.status == "candidate", *work, "{text}");
    }
    eprintln!(
        "[live-model] calls={} cost_usd={:.5}",
        live.calls.lock().unwrap(),
        live.cost.lock().unwrap()
    );
}
