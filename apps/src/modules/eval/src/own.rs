//! 내 지식으로 만드는 시험. `eval.build` 가 쌓인 지식에서 문제를 만들어 `<home>/data/eval/questions.yaml` 에 두고,
//! `eval.answers` 가 Run 이 시작할 때 받는 관련 지식만 보고 답하게 해서 채점한다.
//! 문제는 이 컴퓨터의 지식으로 만든 것이라 이 컴퓨터 밖으로 나가지 않는다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_knowledge::Statement;
use tting_task_manager_knowledge::memory::Judge;
use tting_task_manager_runtime::Ctx;

use crate::{Question, QuestionSet};

const SKILL: &str = "knowledge/knowledge-eval";
/// 모델 한 번에 만드는 문제 수.
const BATCH: usize = 20;
/// 한꺼번에 묻는 답 · 채점 수.
const PARALLEL: usize = 4;
const TIMEOUT: Duration = Duration::from_secs(180);
const NOW_CHARS: usize = 600;

/// 묶음마다 만드는 문제 수. `find` 는 문장으로 묻는 것과 영어 검색어로 묻는 것이 이만큼씩 나온다.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(default)]
pub struct BuildArgs {
    pub find: usize,
    pub id: usize,
    pub updated: usize,
    pub unsettled: usize,
    pub unknown: usize,
}

impl Default for BuildArgs {
    fn default() -> Self {
        Self {
            find: 30,
            id: 20,
            updated: 20,
            unsettled: 20,
            unknown: 10,
        }
    }
}

static QUESTIONS: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {"items": {"type": "array", "items": {
            "type": "object",
            "properties": {"i": {"type": "integer"}, "q": {"type": "string"}, "answer": {"type": "string"}, "not": {"type": ["string", "null"]}},
            "required": ["i", "q", "answer"], "additionalProperties": false,
        }}},
        "required": ["items"], "additionalProperties": false,
    })
});

static ANSWER: LazyLock<Value> = LazyLock::new(
    || json!({"type": "object", "properties": {"answer": {"type": "string"}}, "required": ["answer"], "additionalProperties": false}),
);

static GRADE: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {"reasoning": {"type": "string"}, "correct": {"type": "boolean"}},
        "required": ["reasoning", "correct"], "additionalProperties": false,
    })
});

pub(crate) fn path(ctx: &Ctx) -> PathBuf {
    ctx.paths.data_dir().join("eval").join("questions.yaml")
}

fn last_path(ctx: &Ctx) -> PathBuf {
    ctx.paths.runtime_dir().join("eval-answers-last.json")
}

fn system(ctx: &Ctx, section: &str) -> AppResult<String> {
    ctx.skills.get().render(
        SKILL,
        section,
        &tting_task_manager_skills::slots! {"language" => ctx.lang_label()},
    )
}

/// 키의 해시 순: 다시 만들어도 같은 진술이 뽑힌다.
fn pick<'a>(from: impl Iterator<Item = &'a Statement>, n: usize) -> Vec<&'a Statement> {
    let mut v: Vec<(String, &Statement)> = from.map(|s| (sha256_hex(&s.key), s)).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v.into_iter().take(n).map(|(_, s)| s).collect()
}

fn id_of(s: &Statement) -> String {
    s.urn_id.clone().unwrap_or_else(|| s.key.clone())
}

/// `ABC-123` 꼴의 번호 가운데 진술 하나에만 나오는 것. `(번호, 진술)`.
fn lone_ids(all: &[Statement]) -> Vec<(String, &Statement)> {
    let mut seen: BTreeMap<String, Vec<&Statement>> = BTreeMap::new();
    for s in all {
        let text = format!("{} {}", s.title, s.now);
        let bytes = text.as_bytes();
        let mut found: Vec<String> = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_uppercase() {
                i += 1;
            }
            let letters = i - start;
            if (2..=6).contains(&letters) && i < bytes.len() && bytes[i] == b'-' {
                let digits_from = i + 1;
                let mut j = digits_from;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                let boundary = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
                if j > digits_from && boundary {
                    found.push(text[start..j].to_string());
                    i = j;
                    continue;
                }
            }
            i = i.max(start + 1);
        }
        found.sort();
        found.dedup();
        for id in found {
            seen.entry(id).or_default().push(s);
        }
    }
    seen.into_iter()
        .filter(|(_, v)| v.len() == 1)
        .map(|(id, v)| (id, v[0]))
        .collect()
}

struct Draft<'a> {
    group: &'static str,
    of: &'a Statement,
}

/// 쌓인 지식에서 문제를 만든다. 번호로 찾는 문제는 모델 없이, 나머지는 모델이 쓴다.
pub async fn build_from(
    all: &[Statement],
    writer: &Judge,
    system: &str,
    a: &BuildArgs,
) -> AppResult<Vec<Question>> {
    let settled = || all.iter().filter(|s| !s.unsettled);
    let mut drafts: Vec<Draft<'_>> = Vec::new();
    for s in pick(settled(), a.find) {
        drafts.push(Draft {
            group: "find",
            of: s,
        });
        drafts.push(Draft {
            group: "find_keywords",
            of: s,
        });
    }
    for s in pick(settled().filter(|s| !s.was.is_empty()), a.updated) {
        drafts.push(Draft {
            group: "updated",
            of: s,
        });
    }
    for s in pick(all.iter().filter(|s| s.unsettled), a.unsettled) {
        drafts.push(Draft {
            group: "unsettled",
            of: s,
        });
    }
    // 찾기 문제와 겹치지 않게 뒤에서부터 고른다
    let mut rest = pick(settled(), usize::MAX);
    rest.reverse();
    for s in rest.into_iter().take(a.unknown) {
        drafts.push(Draft {
            group: "unknown",
            of: s,
        });
    }

    let mut out: Vec<Question> = lone_ids(all)
        .into_iter()
        .take(a.id)
        .enumerate()
        .map(|(n, (id, s))| Question {
            id: format!("id-{:03}", n + 1),
            group: "id".into(),
            q: id,
            expect: vec![id_of(s)],
            answer: Some(clip(&s.now, NOW_CHARS)),
            not: None,
        })
        .collect();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for chunk in drafts.chunks(BATCH) {
        let items: Vec<Value> = chunk
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let mut v = json!({"i": i, "group": d.group, "type": d.of.typ, "now": clip(&d.of.now, NOW_CHARS)});
                if d.group == "updated" {
                    v["was"] = json!(d.of.was.iter().take(3).map(|w| clip(w, NOW_CHARS)).collect::<Vec<_>>());
                }
                v
            })
            .collect();
        let input = tting_task_manager_scrub::scrub(&json!({"items": items}).to_string());
        let written = writer.judge(system, &input, &QUESTIONS).await?;
        for w in written["items"].as_array().into_iter().flatten() {
            let Some(d) = w["i"].as_u64().and_then(|i| chunk.get(i as usize)) else {
                continue;
            };
            let text = |k: &str| {
                w[k].as_str()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
            };
            let (Some(q), Some(answer)) = (text("q"), text("answer")) else {
                continue;
            };
            let n = counts.entry(d.group).or_default();
            *n += 1;
            out.push(Question {
                id: format!("{}-{:03}", d.group.replace('_', "-"), *n),
                group: d.group.into(),
                q,
                // 기억에 없는 것을 묻는 문제는 찾아야 할 것이 없다
                expect: if d.group == "unknown" {
                    Vec::new()
                } else {
                    vec![id_of(d.of)]
                },
                answer: Some(answer),
                not: text("not"),
            });
        }
    }
    Ok(out)
}

fn write_set(path: &Path, set: &QuestionSet) -> AppResult<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(AppError::internal)?;
    }
    let text = serde_yaml::to_string(set).map_err(AppError::internal)?;
    std::fs::write(path, text).map_err(AppError::internal)
}

fn group_counts(questions: &[Question]) -> BTreeMap<String, usize> {
    let mut groups = BTreeMap::new();
    for q in questions {
        *groups.entry(q.group.clone()).or_default() += 1;
    }
    groups
}

/// `eval.build`: 쌓인 지식으로 문제를 만들어 파일에 쓴다. 있던 문제는 새 것으로 바꾼다.
pub(crate) async fn build(ctx: &Ctx, a: &BuildArgs) -> AppResult<Value> {
    let all = tting_task_manager_knowledge::statements(ctx)?;
    if all.is_empty() {
        return Err(AppError::not_found("no knowledge to make questions from"));
    }
    let writer = Judge::live(ctx.config().models.batch, TIMEOUT, ctx.lang());
    let questions = build_from(&all, &writer, &system(ctx, "questions")?, a).await?;
    let set = QuestionSet { k: 5, questions };
    let path = path(ctx);
    write_set(&path, &set)?;
    Ok(json!({
        "path": path, "statements": all.len(), "total": set.questions.len(), "groups": group_counts(&set.questions),
    }))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Graded {
    pub id: String,
    pub group: String,
    pub q: String,
    pub answer: String,
    pub correct: bool,
    pub reasoning: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnswerReport {
    pub at: DateTime<Utc>,
    pub total: usize,
    pub correct: usize,
    pub rate: f64,
    /// 묶음마다 `{total, correct, rate}`.
    pub groups: BTreeMap<String, Value>,
    pub answers: Vec<Graded>,
}

pub struct Graders<'a> {
    pub reader: &'a Judge,
    pub answer_system: &'a str,
    pub marker: &'a Judge,
    pub grade_system: &'a str,
}

/// 문제 하나: `knowledge`(Run 이 받는 관련 지식 글)만 보고 답하게 하고 채점한다.
pub async fn ask(g: &Graders<'_>, q: &Question, knowledge: Option<&str>) -> AppResult<Graded> {
    let input = json!({"knowledge": knowledge, "question": q.q});
    let said = g
        .reader
        .judge(
            g.answer_system,
            &tting_task_manager_scrub::scrub(&input.to_string()),
            &ANSWER,
        )
        .await?;
    let answer = said["answer"].as_str().unwrap_or_default().to_string();
    let input = json!({"group": q.group, "question": q.q, "expected": q.answer, "must_not": q.not, "answer": answer});
    let mark = g
        .marker
        .judge(
            g.grade_system,
            &tting_task_manager_scrub::scrub(&input.to_string()),
            &GRADE,
        )
        .await?;
    Ok(Graded {
        id: q.id.clone(),
        group: q.group.clone(),
        q: q.q.clone(),
        answer,
        correct: mark["correct"] == true,
        reasoning: mark["reasoning"].as_str().unwrap_or_default().to_string(),
    })
}

pub fn report(answers: Vec<Graded>) -> AnswerReport {
    let mut groups: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for a in &answers {
        let g = groups.entry(a.group.clone()).or_default();
        g.0 += 1;
        g.1 += a.correct as usize;
    }
    let rate = |correct: usize, total: usize| {
        if total == 0 {
            0.0
        } else {
            ((correct as f64 / total as f64) * 1000.0).round() / 1000.0
        }
    };
    let correct = answers.iter().filter(|a| a.correct).count();
    AnswerReport {
        at: Utc::now(),
        total: answers.len(),
        correct,
        rate: rate(correct, answers.len()),
        groups: groups
            .into_iter()
            .map(|(k, (total, correct))| {
                (
                    k,
                    json!({"total": total, "correct": correct, "rate": rate(correct, total)}),
                )
            })
            .collect(),
        answers,
    }
}

/// 답이 달린 문제마다 Run 이 받는 관련 지식을 찾아 답하게 하고 채점한다.
pub(crate) async fn answer_all(
    ctx: &Ctx,
    set: &QuestionSet,
    g: &Graders<'_>,
) -> AppResult<AnswerReport> {
    let asked: Vec<&Question> = set
        .questions
        .iter()
        .filter(|q| q.answer.is_some())
        .collect();
    if asked.is_empty() {
        return Err(AppError::invalid(
            "the question file has no answers to mark; run `tting-task-manager eval build` first",
        ));
    }
    let mut graded = Vec::new();
    for some in asked.chunks(PARALLEL) {
        for done in futures::future::join_all(some.iter().map(|q| one(ctx, g, q))).await {
            graded.push(done?);
        }
    }
    Ok(report(graded))
}

async fn one(ctx: &Ctx, g: &Graders<'_>, q: &Question) -> AppResult<Graded> {
    let knowledge = tting_task_manager_knowledge::run_context::related(ctx, &q.q).await?;
    ask(g, q, knowledge.as_deref()).await
}

/// `eval.answers`: 답을 채점하고 마지막 결과를 남긴다.
pub(crate) async fn answers(ctx: &Ctx) -> AppResult<AnswerReport> {
    let set = crate::load_questions(&crate::questions_path(ctx))?;
    let cfg = ctx.config();
    let reader = Judge::live(cfg.models.batch.clone(), TIMEOUT, ctx.lang());
    let marker = Judge::live(cfg.models.judge.clone(), TIMEOUT, ctx.lang());
    let (answer_system, grade_system) = (system(ctx, "answer")?, system(ctx, "grade")?);
    let rep = answer_all(
        ctx,
        &set,
        &Graders {
            reader: &reader,
            answer_system: &answer_system,
            marker: &marker,
            grade_system: &grade_system,
        },
    )
    .await?;
    let path = last_path(ctx);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(AppError::internal)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(&rep)?).map_err(AppError::internal)?;
    Ok(rep)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use tting_task_manager_base::chat_models::Engine;
    use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};

    use super::*;

    /// 문제는 진술의 말을 그대로 묻고, 답은 받은 지식을 그대로 읊고, 채점은 기대한 말이 답에 들었는지로 한다.
    struct Fake;

    #[async_trait]
    impl JsonModel for Fake {
        async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
            let input: Value = serde_json::from_str(c.input).unwrap();
            let schema = c.schema.to_string();
            let value = if schema.contains("\"items\"") {
                assert!(c.system.contains("in Korean"), "{}", c.system);
                let items: Vec<Value> = input["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|it| {
                        let was = it["was"][0].as_str();
                        assert_eq!(was.is_some(), it["group"] == "updated", "{it}");
                        json!({"i": it["i"], "q": it["now"], "answer": it["now"], "not": was})
                    })
                    .collect();
                json!({"items": items})
            } else if schema.contains("\"correct\"") {
                let (said, want) = (
                    input["answer"].as_str().unwrap(),
                    input["expected"].as_str().unwrap(),
                );
                json!({"reasoning": "r", "correct": said.contains(want)})
            } else {
                json!({"answer": input["knowledge"].as_str().unwrap_or("기억에 없다")})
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
            timeout: TIMEOUT,
            language: "ko".into(),
        }
    }

    fn statement(key: &str, typ: &str, now: &str, was: &[&str]) -> Statement {
        Statement {
            key: key.into(),
            urn_id: Some(format!("unv:{typ}:{key}")),
            typ: typ.into(),
            title: now.into(),
            now: now.into(),
            was: was.iter().map(|w| w.to_string()).collect(),
            unsettled: ["proposal", "goal", "request"].contains(&typ),
        }
    }

    #[tokio::test]
    async fn questions_come_from_what_is_saved_group_by_group() {
        let all = [
            statement(
                "a",
                "decision",
                "보고는 #ads-daily 에 올린다 (ADS-412)",
                &["보고는 #ads-report 에 올린다"],
            ),
            statement("b", "fact", "마감은 D+2 다 (ADS-412, ADS-500)", &[]),
            statement("c", "proposal", "보고를 #ads-ops 로 옮기자는 안", &[]),
            statement("d", "rule", "배포는 화요일에만 한다", &[]),
        ];
        let lone: Vec<(String, &str)> = lone_ids(&all)
            .into_iter()
            .map(|(id, s)| (id, s.key.as_str()))
            .collect();
        assert_eq!(
            lone,
            [("ADS-500".to_string(), "b")],
            "두 곳에 나오는 번호는 뺀다"
        );

        let args = BuildArgs {
            find: 2,
            id: 5,
            updated: 5,
            unsettled: 5,
            unknown: 1,
        };
        let qs = build_from(&all, &judge(), "sys in Korean", &args)
            .await
            .unwrap();
        let count = |g: &str| qs.iter().filter(|q| q.group == g).count();
        assert_eq!(
            [
                count("id"),
                count("find"),
                count("find_keywords"),
                count("updated"),
                count("unsettled"),
                count("unknown")
            ],
            [1, 2, 2, 1, 1, 1]
        );
        let of = |g: &str| qs.iter().find(|q| q.group == g).unwrap();
        assert_eq!(
            (of("id").q.as_str(), &of("id").expect),
            ("ADS-500", &vec!["unv:fact:b".to_string()])
        );
        assert_eq!(of("updated").expect, ["unv:decision:a"]);
        assert_eq!(
            of("updated").not.as_deref(),
            Some("보고는 #ads-report 에 올린다")
        );
        assert_eq!(of("unsettled").expect, ["unv:proposal:c"]);
        assert!(of("unknown").expect.is_empty() && of("unknown").answer.is_some());
        assert!(
            qs.iter()
                .filter(|q| q.group.starts_with("find"))
                .all(|q| !q.expect[0].contains("proposal")),
            "찾기 문제는 정해진 것에서만 낸다"
        );

        // 파일에 쓴 것을 다시 읽으면 같다. 찾을 것이 없는 문제는 검색 채점에서 빠진다
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("eval/questions.yaml");
        write_set(
            &path,
            &QuestionSet {
                k: 5,
                questions: qs.clone(),
            },
        )
        .unwrap();
        let read = crate::load_questions(&path).unwrap();
        assert_eq!(read.questions.len(), qs.len());
        assert_eq!(read.questions[0].answer, qs[0].answer);
        let (scored, _) = crate::score(&read, |_, _| async { Ok(Vec::new()) }).await;
        assert_eq!(scored.total, qs.len() - 1);
    }

    #[tokio::test]
    async fn answers_are_marked_from_what_a_run_is_given() {
        let t = tting_task_manager_testkit::TestCtx::sqlite(
            "language: ko\npeople:\n  - {handle: alex, me: true}\nvaults:\n  work: {title: window, default: true}\n",
        )
        .await;
        tting_task_manager_testkit::copy_dir(
            &tting_task_manager_testkit::repo_root().join("src/modules/vault/tests/fixtures/good"),
            &t.paths().vault_root(),
        );
        t.paths().ensure().unwrap();
        let job = tting_task_manager_index::open(&t.ctx, None).await.unwrap();
        job.rebuild().await.unwrap();
        tting_task_manager_knowledge::run_kg_sync(&t.ctx, false, false)
            .await
            .unwrap();
        let all = tting_task_manager_knowledge::statements(&t.ctx).unwrap();
        assert!(all.len() >= 3, "{}", all.len());
        let j = judge();
        let args = BuildArgs {
            find: 3,
            id: 0,
            updated: 0,
            unsettled: 0,
            unknown: 1,
        };
        let questions = build_from(&all, &j, &system(&t.ctx, "questions").unwrap(), &args)
            .await
            .unwrap();
        let set = QuestionSet { k: 5, questions };
        let (answer_system, grade_system) = (
            system(&t.ctx, "answer").unwrap(),
            system(&t.ctx, "grade").unwrap(),
        );
        assert!(answer_system.contains("in Korean") && grade_system.contains("must_not"));
        let rep = answer_all(
            &t.ctx,
            &set,
            &Graders {
                reader: &j,
                answer_system: &answer_system,
                marker: &j,
                grade_system: &grade_system,
            },
        )
        .await
        .unwrap();
        assert_eq!(rep.total, 7);
        // 진술의 말로 물으면 그 진술이 관련 지식에 들어 있다
        assert_eq!(rep.groups["find"]["correct"], 3, "{:?}", rep.answers);
        assert!(
            rep.answers
                .iter()
                .any(|a| a.answer.starts_with("How to read this list"))
        );
        assert_eq!(
            rep.correct,
            rep.answers.iter().filter(|a| a.correct).count()
        );
    }
}
