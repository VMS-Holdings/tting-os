//! tting-os eval 품질 평가.
//! `eval/questions.yaml` 을 앱 서버 RPC `knowledge.search` 로 채점하고, 기준선과 비교해 회귀를 잡는다.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_server_kit::{NoArgs, Rpc};

/// MRR 이 이만큼 떨어지면 회귀.
const MRR_TOLERANCE: f64 = 0.05;
const SEARCH_TIMEOUT: Duration = Duration::from_secs(60);
/// 검색 실패 로그를 보는 기간과 개수.
const MISS_LOG_DAYS: i64 = 30;
const MISS_LOG_LIMIT: i64 = 100;

#[derive(Debug, Clone, Deserialize)]
struct Question {
    id: String,
    #[serde(default)]
    group: String,
    q: String,
    expect: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct QuestionSet {
    #[serde(default = "default_k")]
    k: usize,
    questions: Vec<Question>,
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

/// 검색 결과 항목이 기대값에 맞는가.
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

/// 채점. `search(q, k)` 는 `knowledge.search` 결과 `items`.
async fn score<F, Fut>(set: &QuestionSet, search: F) -> Report
where
    F: Fn(String, usize) -> Fut,
    Fut: Future<Output = AppResult<Vec<Value>>>,
{
    let mut answers = Vec::new();
    for q in &set.questions {
        let (items, error) = match search(q.q.clone(), set.k).await {
            Ok(v) => (v, None),
            Err(e) => (vec![], Some(e.to_string())),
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
    Report {
        at: Utc::now(),
        k: set.k,
        total,
        hits,
        recall: hits as f64 / total.max(1) as f64,
        mrr,
        groups,
        answers,
    }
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

fn questions_path(ctx: &Ctx) -> PathBuf {
    std::env::var_os("TTING_OS_EVAL_QUESTIONS")
        .map(PathBuf::from)
        .unwrap_or_else(|| ctx.paths.apps_home.join("eval/questions.yaml"))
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
            "{} not found; run `tting-os eval baseline` first",
            path.display()
        ))
    })?;
    Ok(serde_json::from_str(&t)?)
}

/// 앱 서버 `/agent/call` 의 `knowledge.search`.
async fn http_search(base: &str, q: &str, k: usize) -> AppResult<Vec<Value>> {
    let v: Value = reqwest::Client::new()
        .post(format!("{base}/agent/call"))
        .timeout(SEARCH_TIMEOUT)
        .json(&json!({"method": "knowledge.search", "args": {"q": q, "limit": k}}))
        .send()
        .await
        .map_err(|e| AppError::unavailable(format!("app server connection failed: {e}")))?
        .json()
        .await
        .map_err(|e| AppError::unavailable(format!("app server response error: {e}")))?;
    if v["ok"] != true {
        return Err(AppError::unavailable(format!(
            "knowledge.search: {}",
            v["error"]["message"].as_str().unwrap_or("?")
        )));
    }
    Ok(v["value"]["items"].as_array().cloned().unwrap_or_default())
}

async fn run_now(ctx: &Ctx) -> AppResult<Report> {
    let set = load_questions(&questions_path(ctx))?;
    let base = tting_os_base::ports::app_base_url();
    let r = score(&set, |q, k| {
        let base = base.clone();
        async move { http_search(&base, &q, k).await }
    })
    .await;
    if r.answers.iter().all(|a| a.error.is_some()) {
        let e = r.answers[0].error.clone().unwrap_or_default();
        return Err(AppError::unavailable(
            e.trim_start_matches("unavailable: ").to_string(),
        ));
    }
    save(&last_path(ctx), &r)?;
    Ok(r)
}

/// 검색 실패 로그 (search_log: hits = 0) + 마지막 채점에서 놓친 질문.
async fn misses(ctx: &Ctx) -> AppResult<Value> {
    let last = read(&last_path(ctx)).ok();
    let missed: Vec<&Answer> = last
        .as_ref()
        .map(|r| r.answers.iter().filter(|a| !a.hit).collect())
        .unwrap_or_default();
    let log = match ctx.app() {
        Ok(pool) => tting_os_knowledge::search_log::misses(
            pool,
            Utc::now() - chrono::Duration::days(MISS_LOG_DAYS),
            MISS_LOG_LIMIT,
        )
        .await
        .unwrap_or_default(),
        Err(_) => vec![],
    };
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

/// 데스크톱 · CLI 가 부르는 RPC.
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
    r
}

/// 앱 MCP 도구 없음.
pub fn tools(_ctx: Arc<Ctx>, _reg: &mut ToolRegistry) -> AppResult<()> {
    Ok(())
}

/// 주기 루프 없음.
pub fn spawn_loops(_ctx: Arc<Ctx>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_questions_parse() {
        let p = tting_os_testkit::repo_root().join("eval/questions.yaml");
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
                },
                Question {
                    id: "b".into(),
                    group: "g".into(),
                    q: "beta".into(),
                    expect: vec!["beta".into()],
                },
            ],
        };
        let good = score(&set, |q, _| async move {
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
        let bad = score(&set, |q, _| async move {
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
}
