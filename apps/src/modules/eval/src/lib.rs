//! 검색 품질 평가: 질문 파일을 `knowledge.search` 와 같은 검색으로 채점하고 기준선과 비교한다.
//! 질문 파일은 내 지식으로 만든 것(`eval.build`, [`own`])이 있으면 그것, 없으면 저장소의 `eval/questions.yaml`.

pub mod own;

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

/// MRR 이 이만큼 떨어지면 회귀.
const MRR_TOLERANCE: f64 = 0.05;
/// 검색 실패 로그를 보는 기간과 개수.
const MISS_LOG_DAYS: i64 = 30;
const MISS_LOG_LIMIT: i64 = 100;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    #[serde(default)]
    pub group: String,
    pub q: String,
    /// 찾아야 할 것 (키 · urn_id, 또는 제목 · 스니펫에 든 말). 비어 있으면 검색 채점에서 뺀다.
    #[serde(default)]
    pub expect: Vec<String>,
    /// 기억이 뒷받침하는 답. 있으면 `eval.answers` 가 답을 채점한다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// 지금 맞는 것처럼 답하면 안 되는 것 (바뀌기 전 값 · 정해졌다는 말).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionSet {
    #[serde(default = "default_k")]
    pub k: usize,
    pub questions: Vec<Question>,
}

fn default_k() -> usize {
    5
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Answer {
    id: String,
    group: String,
    q: String,
    hit: bool,
    /// 처음 맞힌 순위 (1부터)
    rank: Option<usize>,
    top: Vec<String>,
    error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Report {
    at: DateTime<Utc>,
    k: usize,
    total: usize,
    hits: usize,
    recall: f64,
    mrr: f64,
    groups: serde_json::Map<String, Value>,
    answers: Vec<Answer>,
}

fn load_questions(path: &Path) -> AppResult<QuestionSet> {
    let t = std::fs::read_to_string(path)
        .map_err(|e| AppError::not_found(format!("{}: {e}", path.display())))?;
    let s: QuestionSet =
        serde_yaml::from_str(&t).map_err(|e| AppError::invalid(format!("questions.yaml: {e}")))?;
    if s.questions.is_empty() {
        return Err(AppError::invalid("no question"));
    }
    Ok(s)
}

fn matches(item: &Value, expect: &[String]) -> bool {
    let text = |k: &str| {
        item.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase()
    };
    let (key, urn, title, snip) = (text("key"), text("urn_id"), text("title"), text("snippet"));
    expect.iter().any(|e| {
        let e = e.to_lowercase();
        !e.is_empty()
            && (key == e || urn == e || title.contains(&e) || snip.contains(&e) || key.contains(&e))
    })
}

/// `search(q, k)` 는 `knowledge.search` 결과 `items` 모양.
async fn score<F, Fut>(set: &QuestionSet, search: F) -> (Report, Option<AppError>)
where
    F: Fn(String, usize) -> Fut,
    Fut: Future<Output = AppResult<Vec<Value>>>,
{
    let mut answers = Vec::new();
    let mut first_err = None;
    for q in set.questions.iter().filter(|q| !q.expect.is_empty()) {
        let (items, error) = match search(q.q.clone(), set.k).await {
            Ok(v) => (v, None),
            Err(e) => {
                let text = e.to_string();
                first_err.get_or_insert(e);
                (vec![], Some(text))
            }
        };
        let rank = items
            .iter()
            .take(set.k)
            .position(|it| matches(it, &q.expect))
            .map(|i| i + 1);
        answers.push(Answer {
            id: q.id.clone(),
            group: q.group.clone(),
            q: q.q.clone(),
            hit: rank.is_some(),
            rank,
            top: items
                .iter()
                .take(set.k)
                .map(|i| i["title"].as_str().unwrap_or("").to_string())
                .collect(),
            error,
        });
    }
    let total = answers.len();
    let hits = answers.iter().filter(|a| a.hit).count();
    let mrr = answers
        .iter()
        .map(|a| a.rank.map(|r| 1.0 / r as f64).unwrap_or(0.0))
        .sum::<f64>()
        / total.max(1) as f64;
    let mut groups = serde_json::Map::new();
    for a in &answers {
        let g = groups
            .entry(a.group.clone())
            .or_insert_with(|| json!({"total": 0, "hits": 0}));
        g["total"] = json!(g["total"].as_u64().unwrap_or(0) + 1);
        if a.hit {
            g["hits"] = json!(g["hits"].as_u64().unwrap_or(0) + 1);
        }
    }
    let report = Report {
        at: Utc::now(),
        k: set.k,
        total,
        hits,
        recall: hits as f64 / total.max(1) as f64,
        mrr,
        groups,
        answers,
    };
    (report, first_err)
}

#[derive(Debug, Clone, Serialize)]
struct Comparison {
    regressed: bool,
    recall: (f64, f64),
    mrr: (f64, f64),
    /// 기준선에서 맞혔는데 지금 놓친 질문
    lost: Vec<String>,
    /// 새로 맞힌 질문
    gained: Vec<String>,
}

fn compare(base: &Report, now: &Report) -> Comparison {
    let hit = |r: &Report, id: &str| r.answers.iter().any(|a| a.id == id && a.hit);
    let lost: Vec<String> = base
        .answers
        .iter()
        .filter(|a| a.hit && !hit(now, &a.id))
        .map(|a| a.id.clone())
        .collect();
    let gained: Vec<String> = now
        .answers
        .iter()
        .filter(|a| a.hit && !hit(base, &a.id))
        .map(|a| a.id.clone())
        .collect();
    let regressed =
        !lost.is_empty() || now.recall + 1e-9 < base.recall || now.mrr + MRR_TOLERANCE < base.mrr;
    Comparison {
        regressed,
        recall: (base.recall, now.recall),
        mrr: (base.mrr, now.mrr),
        lost,
        gained,
    }
}

/// 환경 변수로 준 파일 → 내 지식으로 만든 문제 → 저장소의 예시 문제.
fn questions_path(ctx: &Ctx) -> PathBuf {
    if let Some(p) = std::env::var_os("TTING_TASK_MANAGER_EVAL_QUESTIONS") {
        return PathBuf::from(p);
    }
    let own = own::path(ctx);
    if own.exists() {
        own
    } else {
        ctx.paths.apps_home.join("eval/questions.yaml")
    }
}
fn baseline_path(ctx: &Ctx) -> PathBuf {
    ctx.paths.runtime_dir().join("eval-baseline.json")
}
fn last_path(ctx: &Ctx) -> PathBuf {
    ctx.paths.runtime_dir().join("eval-last.json")
}

fn save(path: &Path, r: &Report) -> AppResult<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(AppError::internal)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(r)?).map_err(AppError::internal)
}

fn read(path: &Path) -> AppResult<Report> {
    let t = std::fs::read_to_string(path).map_err(|_| {
        AppError::not_found(format!(
            "{} not found; run `tting-task-manager eval baseline` first",
            path.display()
        ))
    })?;
    Ok(serde_json::from_str(&t)?)
}

/// `knowledge.search` 와 같은 요청 · 같은 거르기.
async fn search(ctx: &Ctx, q: String, k: usize) -> AppResult<Vec<Value>> {
    let out = tting_task_manager_knowledge::hybrid_search(
        ctx,
        &tting_task_manager_knowledge::SearchReq {
            q,
            limit: k.clamp(1, 100),
            semantic: true,
            audience: "personal".into(),
            surface: "cmdk",
            ..Default::default()
        },
    )
    .await?;
    Ok(out
        .items
        .iter()
        .filter(|s| s.candidate.bucket != tting_task_manager_search::Bucket::Chat)
        .map(tting_task_manager_knowledge::search_item)
        .collect())
}

async fn run_now(ctx: &Ctx) -> AppResult<Report> {
    let set = load_questions(&questions_path(ctx))?;
    let (r, first_err) = score(&set, |q, k| search(ctx, q, k)).await;
    if let Some(e) = first_err
        && r.answers.iter().all(|a| a.error.is_some())
    {
        return Err(e);
    }
    save(&last_path(ctx), &r)?;
    Ok(r)
}

/// 검색 실패 로그(hits = 0)와 마지막 채점에서 놓친 질문. 채점한 적이 없으면 질문은 비운다.
async fn misses(ctx: &Ctx) -> AppResult<Value> {
    let last = match std::fs::read_to_string(last_path(ctx)) {
        Ok(t) => Some(serde_json::from_str::<Report>(&t)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(AppError::internal(e)),
    };
    let missed: Vec<&Answer> = last
        .as_ref()
        .map(|r| r.answers.iter().filter(|a| !a.hit).collect())
        .unwrap_or_default();
    let log = tting_task_manager_knowledge::search_log::misses(
        ctx.app_sqlite()?,
        Utc::now() - chrono::Duration::days(MISS_LOG_DAYS),
        MISS_LOG_LIMIT,
    )
    .await?;
    Ok(json!({"questions": missed, "search_log": log}))
}

async fn baseline(ctx: &Ctx) -> AppResult<Report> {
    let rep = run_now(ctx).await?;
    save(&baseline_path(ctx), &rep)?;
    Ok(rep)
}

async fn compare_now(ctx: &Ctx) -> AppResult<Value> {
    let base = read(&baseline_path(ctx))?;
    let now = run_now(ctx).await?;
    Ok(json!({"comparison": compare(&base, &now), "report": now}))
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(
        &ctx,
        "eval.run",
        |c, _: NoArgs| async move { run_now(&c).await },
    );
    r.handle(&ctx, "eval.baseline", |c, _: NoArgs| async move {
        baseline(&c).await
    });
    r.handle(&ctx, "eval.compare", |c, _: NoArgs| async move {
        compare_now(&c).await
    });
    r.handle(&ctx, "eval.misses", |c, _: NoArgs| async move {
        misses(&c).await
    });
    r.handle(&ctx, "eval.build", |c, a: own::BuildArgs| async move {
        own::build(&c, &a).await
    });
    r.handle(&ctx, "eval.answers", |c, _: NoArgs| async move {
        own::answers(&c).await
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_questions_parse() {
        let p = tting_task_manager_testkit::repo_root().join("eval/questions.yaml");
        let s = load_questions(&p).unwrap();
        for g in ["CQ-1", "CQ-2", "CQ-3", "VINE"] {
            let n = s.questions.iter().filter(|q| q.group == g).count();
            assert!(n >= 1, "{g}");
        }
        assert!(
            s.questions
                .iter()
                .any(|q| q.expect.iter().any(|e| e == "QZ-7741-ORION"))
        );
    }

    #[tokio::test]
    async fn scoring_and_regression() {
        let set = QuestionSet {
            k: 3,
            questions: vec![
                Question {
                    id: "a".into(),
                    group: "g".into(),
                    q: "alpha".into(),
                    expect: vec!["QZ-7741-ORION".into()],
                    answer: None,
                    not: None,
                },
                Question {
                    id: "b".into(),
                    group: "g".into(),
                    q: "beta".into(),
                    expect: vec!["beta".into()],
                    answer: None,
                    not: None,
                },
            ],
        };
        let (good, _) = score(&set, |q, _| async move {
            Ok(if q == "alpha" {
                vec![
                    json!({"title": "x"}),
                    json!({"title": "qz-7741-orion 상태"}),
                ]
            } else {
                vec![json!({"snippet": "BETA doc"})]
            })
        })
        .await;
        assert_eq!(good.hits, 2);
        assert!((good.mrr - 0.75).abs() < 1e-9);
        let (bad, _) = score(&set, |q, _| async move {
            Ok(if q == "alpha" {
                vec![]
            } else {
                vec![json!({"title": "beta"})]
            })
        })
        .await;
        let c = compare(&good, &bad);
        assert!(c.regressed);
        assert_eq!(c.lost, vec!["a"]);
        assert!(!compare(&good, &good).regressed);
        assert!(!compare(&bad, &good).regressed);
    }

    /// 로컬 vault 로 채점 (저장소 전환 전후 비교용):
    /// `TTING_TASK_MANAGER_EVAL_VAULT=<vault 폴더> cargo test -p tting-task-manager-eval local_vault -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn local_vault_score() {
        let Ok(src) = std::env::var("TTING_TASK_MANAGER_EVAL_VAULT") else {
            return;
        };
        let t =
            tting_task_manager_testkit::TestCtx::sqlite("vaults:\n  default: {default: true}\n")
                .await;
        tting_task_manager_testkit::copy_dir(
            std::path::Path::new(&src),
            &t.paths().vault_root().join("default"),
        );
        let job = tting_task_manager_index::open(&t.ctx, None).await.unwrap();
        job.rebuild().await.unwrap();
        let rep = tting_task_manager_knowledge::run_kg_sync(&t.ctx, false, true)
            .await
            .unwrap();
        let set =
            load_questions(&tting_task_manager_testkit::repo_root().join("eval/questions.yaml"))
                .unwrap();
        let (r, _) = score(&set, |q, k| search(&t.ctx, q, k)).await;
        println!(
            "concepts={} recall={:.3} mrr={:.3} hits={}/{}",
            rep.concepts, r.recall, r.mrr, r.hits, r.total
        );
        for a in &r.answers {
            println!("{} rank={:?} top={:?}", a.id, a.rank, a.top);
        }
    }
}
