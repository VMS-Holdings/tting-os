//! 후보 기억 수명주기 — remember · 3단 충돌 게이트 · review · resolve_conflict.
//!
//! short(14일, 링크당 +7일, 최대 28일) → long(OKF 파일) → pinned(최대 20건 / 2,000자).

use std::path::Path;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Duration as Dur, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use serde_yaml::Mapping;
use tting_os_base::hash::{sha256_hex, urn_id};
use tting_os_base::ids::new_id;
use tting_os_base::{AppError, AppResult};
use tting_os_config::Config;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

use crate::ontology::TBox;
use crate::qualifiers::{QualCompat, judge_qualifier_compatibility};

const SHORT_DAYS: i64 = 14;
const LINK_DAYS: i64 = 7;
const MAX_SHORT_DAYS: i64 = 28;
const PIN_MAX: usize = 20;
const PIN_MAX_CHARS: usize = 2000;
const STAGE2_SIMILARITY: f64 = 0.45;
const STAGE3_CONFIDENCE: f64 = 0.7;

/// 판정 모델 (시험은 가짜로 바꾼다).
#[async_trait]
pub trait Judge: Send + Sync {
    async fn judge(&self, system: &str, input: &str, schema: &Value) -> AppResult<Value>;
}

pub struct ModelJudge {
    pub model: String,
    pub timeout: Duration,
}

#[async_trait]
impl Judge for ModelJudge {
    async fn judge(&self, system: &str, input: &str, schema: &Value) -> AppResult<Value> {
        let out = tting_os_model::run_json(tting_os_model::ModelCall {
            model: &self.model,
            system,
            input,
            schema,
            timeout: self.timeout,
        })
        .await?;
        Ok(out.value)
    }
}

/// 만료 연장: 링크 하나당 +7일, 생성 후 28일 상한.
fn extend_expiry(
    created: DateTime<Utc>,
    current: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> DateTime<Utc> {
    let base = current.unwrap_or(created + Dur::days(SHORT_DAYS)).max(now);
    (base + Dur::days(LINK_DAYS)).min(created + Dur::days(MAX_SHORT_DAYS))
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RememberArgs {
    pub text: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default)]
    pub quote: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub source_ref: Option<String>,
    #[serde(default)]
    pub vault: Option<String>,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub fact_key: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub qualifiers: Option<Value>,
    #[serde(default)]
    pub phenomenon_at: Option<String>,
    #[serde(default)]
    pub relations: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RememberResult {
    pub id: String,
    pub status: String,
    pub stage1: Vec<String>,
    pub expires_at: Option<DateTime<Utc>>,
}

fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn content_hash(typ: &str, title: &str, fact_key: Option<&str>, value: Option<&str>) -> String {
    sha256_hex(format!(
        "{typ}|{}|{}|{}",
        norm(title),
        fact_key.unwrap_or(""),
        value.map(norm).unwrap_or_default()
    ))
}

fn person_bundle(tbox: &TBox, t: &str) -> bool {
    ["preference", "feedback", "person"]
        .iter()
        .any(|c| tbox.is_a(t, c))
}

/// 후보 하나를 넣는다. 1단(자동) 게이트를 여기서 돌리고, 2단 의심 쌍은 `pending` 으로 남긴다.
pub async fn remember(
    app: &PgPool,
    kg: Option<&PgPool>,
    cfg: &Config,
    tbox: &TBox,
    a: &RememberArgs,
    now: DateTime<Utc>,
) -> AppResult<RememberResult> {
    let text = tting_os_scrub::scrub(a.text.trim());
    if text.is_empty() {
        return Err(AppError::invalid("`text` is empty"));
    }
    let typ = a
        .kind
        .clone()
        .filter(|k| !k.is_empty())
        .unwrap_or_else(|| "claim".into());
    if !tbox.is_class(&typ) {
        return Err(AppError::invalid(format!("kind not in TBox: {typ}")));
    }
    if let Some(f) = &a.fact_key
        && !tbox.fact_key_re.is_match(f)
    {
        return Err(AppError::invalid(format!(
            "invalid fact_key (<domain>:<subject>.<attribute>): {f}"
        )));
    }
    let vault = match a.vault.as_deref().filter(|v| !v.is_empty()) {
        Some(v) if cfg.vaults.contains_key(v) => v.to_string(),
        Some(v) => return Err(AppError::invalid(format!("unknown vault: {v}"))),
        None => cfg
            .default_vault()
            .ok_or_else(|| AppError::invalid("no vault is configured"))?
            .to_string(),
    };
    let user = person_bundle(tbox, &typ);
    let bundle = if user { "user" } else { "knowledge" };
    let person = if user {
        a.subject
            .clone()
            .or_else(|| cfg.me().map(|p| p.handle.clone()))
    } else {
        None
    };
    let topic = if user {
        None
    } else {
        a.topic.clone().or_else(|| a.subject.clone())
    };
    let title: String = text
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(120)
        .collect();
    let quals = a
        .qualifiers
        .clone()
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    let phen = a
        .phenomenon_at
        .as_deref()
        .and_then(tting_os_vault::okf::parse_time);
    let hash = content_hash(&typ, &title, a.fact_key.as_deref(), a.value.as_deref());
    let mut sources = Vec::new();
    if a.source_url.is_some() || a.quote.is_some() || a.source_ref.is_some() {
        sources.push(json!({"resource": a.source_url.clone().or(a.source_ref.clone()), "quote": a.quote.as_deref().map(tting_os_scrub::scrub), "ref": a.source_ref}));
    }
    let origin = a
        .origin
        .clone()
        .filter(|o| !o.is_empty())
        .unwrap_or_else(|| "remember".into());
    let mut stage1 = Vec::new();

    // 1-a) 같은 content_hash → 출처 병합 + 링크 연장
    let dup: Option<(String, String, DateTime<Utc>, Option<DateTime<Utc>>, Value, String)> = sqlx::query_as(
        "SELECT id, status, created_at, expires_at, sources, tier FROM knowledge_candidates WHERE content_hash = $1 AND vault = $2 AND status IN ('candidate','disputed','confirmed') ORDER BY created_at LIMIT 1",
    )
    .bind(&hash)
    .bind(&vault)
    .fetch_optional(app)
    .await
    .map_err(db_err)?;
    if let Some((id, status, created, exp, old_sources, tier)) = dup {
        let mut merged: Vec<Value> = old_sources.as_array().cloned().unwrap_or_default();
        for s in sources {
            if !merged.contains(&s) {
                merged.push(s);
            }
        }
        let new_exp = if tier == "short" {
            Some(extend_expiry(created, exp, now))
        } else {
            exp
        };
        sqlx::query("UPDATE knowledge_candidates SET sources = $2, links = links + 1, expires_at = $3 WHERE id = $1")
            .bind(&id)
            .bind(Value::Array(merged))
            .bind(new_exp)
            .execute(app)
            .await
            .map_err(db_err)?;
        let _ = status;
        return Ok(RememberResult {
            id,
            status: "merged".into(),
            stage1: vec!["same_content_hash".into()],
            expires_at: new_exp,
        });
    }

    let id = new_id();
    let cref = format!("cand:{id}");
    let mut status = "candidate".to_string();
    let mut supersedes: Option<String> = None;
    let mut checks: Vec<(String, String, &'static str, i32, &'static str, String)> = Vec::new(); // (a, b, verdict, stage, state, reason)

    if let Some(kg) = kg {
        // 1-b) 같은 fact_key 의 확정 지식
        if let Some(fk) = &a.fact_key {
            let rows: Vec<(String, Value, Value, Option<DateTime<Utc>>, Option<DateTime<Utc>>)> = sqlx::query_as(
                "SELECT key, qualifiers, frontmatter, phenomenon_at, result_at FROM nodes WHERE kind = 'concept' AND fact_key = $1 AND vault = $2 AND status IS DISTINCT FROM 'deprecated'",
            )
            .bind(fk)
            .bind(&vault)
            .fetch_all(kg)
            .await
            .map_err(db_err)?;
            for (key, q, fm, p, r) in rows {
                let same_value = fm.get("value").map(|v| {
                    norm(
                        &v.as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| v.to_string()),
                    )
                }) == a.value.as_deref().map(norm);
                match judge_qualifier_compatibility(&quals, &q) {
                    QualCompat::ScopedCoexist => {
                        stage1.push(format!("scoped_coexist:{key}"));
                        checks.push((
                            cref.clone(),
                            key,
                            "scoped_coexist",
                            1,
                            "resolved",
                            "Qualifier 범위가 달라 공존".into(),
                        ));
                    }
                    QualCompat::Same if same_value => {
                        // 이미 확정된 같은 사실 → 후보를 만들지 않는다
                        return Ok(RememberResult {
                            id: key.clone(),
                            status: "merged".into(),
                            stage1: vec![format!("duplicate_of:{key}")],
                            expires_at: None,
                        });
                    }
                    QualCompat::Same => {
                        let human = fm
                            .pointer("/verified/by")
                            .and_then(Value::as_str)
                            .is_some_and(|b| b.starts_with("human:"));
                        let old_t = p.or(r);
                        let newer = match (phen.or(Some(now)), old_t) {
                            (Some(n), Some(o)) => n > o,
                            _ => true,
                        };
                        if newer && !human {
                            stage1.push(format!("supersede:{key}"));
                            supersedes = Some(key.clone());
                            checks.push((
                                cref.clone(),
                                key,
                                "supersede",
                                1,
                                "resolved",
                                "같은 fact_key·qualifiers 의 더 최신 사실 → 자동 대체".into(),
                            ));
                        } else if human {
                            stage1.push(format!("human_protected:{key}"));
                            status = "disputed".into();
                            checks.push((
                                cref.clone(),
                                key,
                                "contradict",
                                3,
                                "open",
                                "사람이 확정한 지식은 자동으로 덮어쓰지 않습니다".into(),
                            ));
                        } else {
                            stage1.push(format!("older_than:{key}"));
                            checks.push((
                                cref.clone(),
                                key,
                                "pending",
                                2,
                                "open",
                                "더 오래된 시점의 다른 값".into(),
                            ));
                        }
                    }
                }
            }
        }
        // 2단 의심 쌍: 제목이 비슷한 같은 vault 의 진술
        if tbox.is_claim(&typ) {
            let sim: Vec<(String,)> = sqlx::query_as(
                "SELECT key FROM nodes WHERE kind = 'concept' AND vault = $1 AND status IS DISTINCT FROM 'deprecated'
                   AND type = ANY($3) AND similarity(COALESCE(title,''), $2) > $4 AND NOT (key = ANY($5))
                 ORDER BY similarity(COALESCE(title,''), $2) DESC LIMIT 3",
            )
            .bind(&vault)
            .bind(&title)
            .bind(tbox.class_order.iter().filter(|c| tbox.is_claim(c)).cloned().collect::<Vec<_>>())
            .bind(STAGE2_SIMILARITY as f32)
            .bind(checks.iter().map(|c| c.1.clone()).collect::<Vec<_>>())
            .fetch_all(kg)
            .await
            .map_err(db_err)?;
            for (k,) in sim {
                checks.push((
                    cref.clone(),
                    k,
                    "pending",
                    2,
                    "open",
                    "제목이 비슷한 확정 진술".into(),
                ));
            }
        }
    }
    let expires = now + Dur::days(SHORT_DAYS);
    sqlx::query(
        "INSERT INTO knowledge_candidates (id, vault, bundle, type, title, body, topic, person, fact_key, value, qualifiers, phenomenon_at,
            sources, tier, status, content_hash, origin, origin_ref, expires_at, quote, relations, supersedes)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,'short',$14,$15,$16,$17,$18,$19,$20,$21)",
    )
    .bind(&id)
    .bind(&vault)
    .bind(bundle)
    .bind(&typ)
    .bind(&title)
    .bind(&text)
    .bind(&topic)
    .bind(&person)
    .bind(&a.fact_key)
    .bind(&a.value)
    .bind(&quals)
    .bind(phen)
    .bind(Value::Array(sources))
    .bind(&status)
    .bind(&hash)
    .bind(&origin)
    .bind(&a.source_ref)
    .bind(expires)
    .bind(a.quote.as_deref().map(tting_os_scrub::scrub))
    .bind(a.relations.clone().filter(Value::is_array).unwrap_or_else(|| json!([])))
    .bind(&supersedes)
    .execute(app)
    .await
    .map_err(db_err)?;
    for (x, y, verdict, stage, state, reason) in checks {
        sqlx::query(
            "INSERT INTO knowledge_checks (id, a, b, verdict, stage, state, reason, resolved_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7, CASE WHEN $6 = 'resolved' THEN now() END) ON CONFLICT (a, b) DO NOTHING",
        )
        .bind(format!("chk_{}", new_id()))
        .bind(x)
        .bind(y)
        .bind(verdict)
        .bind(stage)
        .bind(state)
        .bind(reason)
        .execute(app)
        .await
        .map_err(db_err)?;
    }
    Ok(RememberResult {
        id,
        status,
        stage1,
        expires_at: Some(expires),
    })
}

fn conflict_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "verdict": {"type": "string", "enum": ["contradict", "supersede", "scoped_coexist", "unrelated"]},
            "confidence": {"type": "number", "minimum": 0, "maximum": 1},
            "reason": {"type": "string"}
        },
        "required": ["verdict", "confidence", "reason"]
    })
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Candidate {
    pub id: String,
    pub vault: String,
    pub bundle: String,
    #[sqlx(rename = "type")]
    #[serde(rename = "type")]
    pub typ: String,
    pub title: String,
    pub body: String,
    pub topic: Option<String>,
    pub person: Option<String>,
    pub fact_key: Option<String>,
    pub value: Option<String>,
    pub qualifiers: Value,
    pub phenomenon_at: Option<DateTime<Utc>>,
    pub sources: Value,
    pub tier: String,
    pub status: String,
    pub links: i32,
    pub origin: String,
    pub origin_ref: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub file_path: Option<String>,
    pub created_at: DateTime<Utc>,
    pub decided_at: Option<DateTime<Utc>>,
    pub decided_by: Option<String>,
    pub quote: Option<String>,
    pub urn_id: Option<String>,
    pub relations: Value,
    pub supersedes: Option<String>,
}

pub const CAND_COLS: &str = "id, vault, bundle, type, title, body, topic, person, fact_key, value, qualifiers, phenomenon_at, sources, tier, status, links,
  origin, origin_ref, expires_at, file_path, created_at, decided_at, decided_by, quote, urn_id, relations, supersedes";

pub async fn get_candidate(app: &PgPool, id: &str) -> AppResult<Candidate> {
    sqlx::query_as(&format!(
        "SELECT {CAND_COLS} FROM knowledge_candidates WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(app)
    .await
    .map_err(db_err)?
    .ok_or_else(|| AppError::not_found(format!("candidate {id}")))
}

async fn record_truth(
    app: &PgPool,
    runtime_dir: &Path,
    subject: &str,
    verdict: &str,
    by: &str,
    reason: Option<&str>,
    other: Option<&str>,
) -> AppResult<()> {
    let row: (i64, DateTime<Utc>) = sqlx::query_as("INSERT INTO truth_judgments (subject, verdict, decided_by, reason, other) VALUES ($1,$2,$3,$4,$5) RETURNING id, at")
        .bind(subject)
        .bind(verdict)
        .bind(by)
        .bind(reason)
        .bind(other)
        .fetch_one(app)
        .await
        .map_err(db_err)?;
    crate::meta::append_judgment(
        runtime_dir,
        &json!({"id": row.0, "subject": subject, "verdict": verdict, "decided_by": by, "reason": reason, "other": other, "at": row.1}),
    );
    Ok(())
}

/// 열린 2단 판정을 최대 `max` 건 처리한다. 처리 건수.
pub async fn judge_pending(
    app: &PgPool,
    kg: &PgPool,
    vault_root: &Path,
    runtime_dir: &Path,
    judge: &dyn Judge,
    system: &str,
    max: i64,
) -> AppResult<usize> {
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT id, a, b FROM knowledge_checks WHERE stage = 2 AND verdict = 'pending' AND state = 'open' ORDER BY created_at LIMIT $1")
            .bind(max)
            .fetch_all(app)
            .await
            .map_err(db_err)?;
    let mut n = 0;
    for (chk, a, b) in rows {
        let Some(cid) = a.strip_prefix("cand:") else {
            continue;
        };
        let cand = match get_candidate(app, cid).await {
            Ok(c) => c,
            Err(_) => {
                sqlx::query("UPDATE knowledge_checks SET state = 'resolved', verdict = 'unrelated', resolved_at = now(), reason = '후보 없음' WHERE id = $1").bind(&chk).execute(app).await.map_err(db_err)?;
                continue;
            }
        };
        let other: Option<(Option<String>, Option<String>, Option<String>, Value, Value)> =
            sqlx::query_as(
                "SELECT type, title, path, qualifiers, frontmatter FROM nodes WHERE key = $1",
            )
            .bind(&b)
            .fetch_optional(kg)
            .await
            .map_err(db_err)?;
        let Some((otype, otitle, opath, oq, ofm)) = other else {
            sqlx::query("UPDATE knowledge_checks SET state = 'resolved', verdict = 'unrelated', resolved_at = now(), reason = '대상 노드 없음' WHERE id = $1").bind(&chk).execute(app).await.map_err(db_err)?;
            continue;
        };
        let obody = opath
            .as_deref()
            .and_then(|p| std::fs::read_to_string(vault_root.join(p)).ok())
            .map(|t| {
                tting_os_vault::fm::split(&t)
                    .1
                    .chars()
                    .take(1500)
                    .collect::<String>()
            })
            .unwrap_or_default();
        let input = json!({
            "a": {"type": cand.typ, "title": cand.title, "body": cand.body.chars().take(1500).collect::<String>(), "fact_key": cand.fact_key, "value": cand.value, "qualifiers": cand.qualifiers, "phenomenon_at": cand.phenomenon_at},
            "b": {"type": otype, "title": otitle, "body": obody, "fact_key": ofm.get("fact_key"), "value": ofm.get("value"), "qualifiers": oq, "phenomenon_at": ofm.pointer("/time/phenomenon_at")},
        });
        let out = judge
            .judge(
                system,
                &tting_os_scrub::scrub(&input.to_string()),
                &conflict_schema(),
            )
            .await?;
        let verdict = out
            .get("verdict")
            .and_then(Value::as_str)
            .unwrap_or("unrelated")
            .to_string();
        let conf = out.get("confidence").and_then(Value::as_f64).unwrap_or(0.0);
        let reason = out
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let human = ofm
            .pointer("/verified/by")
            .and_then(Value::as_str)
            .is_some_and(|x| x.starts_with("human:"));
        let both_decisions = cand.typ == "decision" && otype.as_deref() == Some("decision");
        let (stage, state, v) = match verdict.as_str() {
            "contradict" if both_decisions || human || conf < STAGE3_CONFIDENCE => {
                (3, "open", "contradict")
            }
            "contradict" => (2, "resolved", "contradict"),
            "supersede" if human => (3, "open", "supersede"),
            "supersede" => (2, "resolved", "supersede"),
            "scoped_coexist" => (2, "resolved", "scoped_coexist"),
            _ => (2, "resolved", "unrelated"),
        };
        sqlx::query("UPDATE knowledge_checks SET verdict = $2, stage = $3, state = $4, reason = $5, confidence = $6, resolved_at = CASE WHEN $4 = 'resolved' THEN now() END WHERE id = $1")
            .bind(&chk)
            .bind(v)
            .bind(stage)
            .bind(state)
            .bind(&reason)
            .bind(conf as f32)
            .execute(app)
            .await
            .map_err(db_err)?;
        match v {
            "contradict" => {
                sqlx::query("UPDATE knowledge_candidates SET status = 'disputed' WHERE id = $1 AND status = 'candidate'").bind(cid).execute(app).await.map_err(db_err)?;
                record_truth(
                    app,
                    runtime_dir,
                    &a,
                    "disputed",
                    "judge",
                    Some(&reason),
                    Some(&b),
                )
                .await?;
            }
            "supersede" if state == "resolved" => {
                sqlx::query("UPDATE knowledge_candidates SET supersedes = COALESCE(supersedes, $2) WHERE id = $1").bind(cid).bind(&b).execute(app).await.map_err(db_err)?;
            }
            "scoped_coexist" => {
                record_truth(
                    app,
                    runtime_dir,
                    &a,
                    "scoped_coexist",
                    "judge",
                    Some(&reason),
                    Some(&b),
                )
                .await?
            }
            _ => {}
        }
        n += 1;
    }
    Ok(n)
}

#[derive(Debug, Clone, Serialize)]
pub struct ReviewResult {
    pub id: String,
    pub status: String,
    pub file_path: Option<String>,
    pub urn_id: Option<String>,
}

fn yv(v: &Value) -> serde_yaml::Value {
    serde_yaml::to_value(v).unwrap_or(serde_yaml::Value::Null)
}

fn ys(s: &str) -> serde_yaml::Value {
    serde_yaml::Value::String(s.into())
}

/// 확정 OKF 머리말.
fn build_frontmatter(
    c: &Candidate,
    slug: &str,
    pinned: bool,
    verified_by: &str,
    now_iso: &str,
    supersedes_to: Option<&str>,
) -> Mapping {
    let mut m = Mapping::new();
    m.insert(ys("type"), ys(&c.typ));
    m.insert(ys("id"), ys(slug));
    m.insert(ys("urn_id"), ys(&urn_id(&c.typ, &c.id)));
    m.insert(ys("title"), ys(&c.title));
    let desc: String = c
        .body
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200)
        .collect();
    if !desc.is_empty() && desc != c.title {
        m.insert(ys("description"), ys(&desc));
    }
    m.insert(ys("status"), ys("stable"));
    m.insert(ys("rank"), ys("preferred"));
    m.insert(ys("doc_date"), ys(&now_iso[..10]));
    if let Some(f) = &c.fact_key {
        m.insert(ys("fact_key"), ys(f));
    }
    if let Some(v) = &c.value {
        m.insert(ys("value"), ys(v));
    }
    if c.qualifiers.as_object().is_some_and(|o| !o.is_empty()) {
        m.insert(ys("qualifiers"), yv(&c.qualifiers));
    }
    let phen = tting_os_vault::kst_iso(c.phenomenon_at.unwrap_or(c.created_at));
    let mut t = Mapping::new();
    t.insert(ys("phenomenon_at"), ys(&phen));
    t.insert(ys("result_at"), ys(now_iso));
    m.insert(ys("time"), serde_yaml::Value::Mapping(t));
    if pinned {
        m.insert(ys("pinned"), serde_yaml::Value::Bool(true));
    }
    let sources: Vec<Value> = c
        .sources
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let r = s.get("resource").and_then(Value::as_str)?;
            let mut o = serde_json::Map::new();
            o.insert("resource".into(), json!(r));
            if let Some(q) = s.get("quote").and_then(Value::as_str) {
                o.insert("quote".into(), json!(q));
            }
            Some(Value::Object(o))
        })
        .collect();
    if !sources.is_empty() {
        m.insert(ys("sources"), yv(&Value::Array(sources)));
    }
    let mut rels: Vec<Value> = c
        .relations
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r.get("rel").is_some() && r.get("to").is_some())
        .collect();
    if let Some(to) = supersedes_to {
        rels.push(json!({"rel": "supersedes", "to": to}));
    }
    if !rels.is_empty() {
        m.insert(ys("relations"), yv(&Value::Array(rels)));
    }
    let created = tting_os_vault::kst_iso(c.created_at);
    let mut g = Mapping::new();
    g.insert(ys("by"), ys(&tting_os_vault::generated_by()));
    g.insert(ys("at"), ys(&created));
    m.insert(ys("generated"), serde_yaml::Value::Mapping(g));
    let mut v = Mapping::new();
    v.insert(ys("by"), ys(verified_by));
    v.insert(ys("at"), ys(now_iso));
    m.insert(ys("verified"), serde_yaml::Value::Mapping(v));
    m
}

/// pinned 상한 확인 (kg pinned 노드 + pinned 후보).
async fn check_pin_cap(app: &PgPool, kg: Option<&PgPool>, extra: &Candidate) -> AppResult<()> {
    let mut items: Vec<String> = sqlx::query_scalar("SELECT title || ' ' || body FROM knowledge_candidates WHERE tier = 'pinned' AND status = 'confirmed' AND file_path IS NULL")
        .fetch_all(app)
        .await
        .map_err(db_err)?;
    if let Some(kg) = kg {
        let k: Vec<String> = sqlx::query_scalar("SELECT COALESCE(title,'') || ' ' || COALESCE(description,'') FROM nodes WHERE kind = 'concept' AND pinned").fetch_all(kg).await.map_err(db_err)?;
        items.extend(k);
    }
    items.push(format!("{} {}", extra.title, extra.body));
    let chars: usize = items.iter().map(|s| s.chars().count()).sum();
    if items.len() > PIN_MAX || chars > PIN_MAX_CHARS {
        return Err(AppError::conflict(format!(
            "pinned limit exceeded ({} items/{} chars, max {PIN_MAX}/{PIN_MAX_CHARS})",
            items.len(),
            chars
        )));
    }
    Ok(())
}

pub struct ReviewCtx<'a> {
    pub app: &'a PgPool,
    pub kg: Option<&'a PgPool>,
    pub vault_root: &'a Path,
    pub runtime_dir: &'a Path,
    pub verified_by: String,
    pub now_iso: String,
}

/// `review_knowledge`: confirm · pin → OKF 파일 쓰기, reject → 반려.
pub async fn review(rc: &ReviewCtx<'_>, id: &str, verdict: &str) -> AppResult<ReviewResult> {
    let c = get_candidate(rc.app, id).await?;
    if !["candidate", "disputed"].contains(&c.status.as_str())
        && !(verdict == "pin" && c.status == "confirmed")
    {
        return Err(AppError::conflict(format!(
            "candidate already handled ({})",
            c.status
        )));
    }
    match verdict {
        "reject" => {
            sqlx::query("UPDATE knowledge_candidates SET status = 'rejected', decided_at = now(), decided_by = 'human' WHERE id = $1").bind(id).execute(rc.app).await.map_err(db_err)?;
            record_truth(
                rc.app,
                rc.runtime_dir,
                &format!("cand:{id}"),
                "rejected",
                "human",
                None,
                None,
            )
            .await?;
            Ok(ReviewResult {
                id: id.into(),
                status: "rejected".into(),
                file_path: None,
                urn_id: None,
            })
        }
        "confirm" | "pin" => {
            let pin = verdict == "pin";
            if pin {
                check_pin_cap(rc.app, rc.kg, &c).await?;
            }
            if c.status == "confirmed" {
                // 이미 파일이 있으면 머리말만 pinned
                if let Some(p) = &c.file_path {
                    tting_os_vault::write::update_frontmatter(
                        rc.vault_root,
                        &format!("{}/{}", c.vault, p),
                        |m| {
                            m.insert(ys("pinned"), serde_yaml::Value::Bool(true));
                        },
                    )?;
                }
                sqlx::query("UPDATE knowledge_candidates SET tier = 'pinned' WHERE id = $1")
                    .bind(id)
                    .execute(rc.app)
                    .await
                    .map_err(db_err)?;
                return Ok(ReviewResult {
                    id: id.into(),
                    status: "confirmed".into(),
                    file_path: c.file_path,
                    urn_id: c.urn_id,
                });
            }
            let mut sup_to: Option<String> = None;
            let mut sup_path: Option<String> = None;
            if let (Some(k), Some(kg)) = (&c.supersedes, rc.kg) {
                let r: Option<(Option<String>, Option<String>)> =
                    sqlx::query_as("SELECT urn_id, path FROM nodes WHERE key = $1")
                        .bind(k)
                        .fetch_optional(kg)
                        .await
                        .map_err(db_err)?;
                if let Some((u, p)) = r {
                    sup_to = u;
                    sup_path = p;
                }
            }
            let date = &rc.now_iso[..10];
            let slug_base = tting_os_vault::write::slugify(&c.title);
            let slug = format!(
                "{}-{}-{}",
                c.typ.replace('_', "-"),
                date.replace('-', ""),
                if slug_base.is_empty() {
                    c.id.to_lowercase()[..8].to_string()
                } else {
                    slug_base
                }
            );
            let fm = build_frontmatter(
                &c,
                &slug,
                pin,
                &rc.verified_by,
                &rc.now_iso,
                sup_to.as_deref(),
            );
            let dir = if c.bundle == "user" {
                c.person.clone().unwrap_or_else(|| "me".into())
            } else {
                c.topic
                    .as_deref()
                    .map(tting_os_vault::write::slugify)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "general".into())
            };
            let body = format!("{}\n", c.body.trim());
            let rel = tting_os_vault::write::write_concept(
                rc.vault_root,
                &tting_os_vault::write::NewConcept {
                    vault: &c.vault,
                    bundle: &c.bundle,
                    dir: &dir,
                    slug: &slug,
                    frontmatter: fm.clone(),
                    body: &body,
                    date,
                },
            )?;
            if let Some(p) = sup_path {
                // 삭제 금지 — 대체된 진술은 deprecated
                let _ = tting_os_vault::write::update_frontmatter(rc.vault_root, &p, |m| {
                    m.insert(ys("status"), ys("deprecated"));
                    m.insert(ys("rank"), ys("deprecated"));
                });
            }
            let urn = tting_os_vault::fm::get_str(&fm, "urn_id");
            let rel_in_vault = rel.clone();
            sqlx::query(
                "UPDATE knowledge_candidates SET status = 'confirmed', tier = $2, file_path = $3, urn_id = $4, decided_at = now(), decided_by = 'human', expires_at = NULL WHERE id = $1",
            )
            .bind(id)
            .bind(if pin { "pinned" } else { "long" })
            .bind(&rel_in_vault)
            .bind(&urn)
            .execute(rc.app)
            .await
            .map_err(db_err)?;
            record_truth(
                rc.app,
                rc.runtime_dir,
                &format!("cand:{id}"),
                "confirmed",
                "human",
                None,
                urn.as_deref(),
            )
            .await?;
            if let Some(k) = &c.supersedes {
                record_truth(
                    rc.app,
                    rc.runtime_dir,
                    k,
                    "superseded",
                    "human",
                    Some("새 진술로 대체"),
                    urn.as_deref(),
                )
                .await?;
            }
            Ok(ReviewResult {
                id: id.into(),
                status: "confirmed".into(),
                file_path: Some(format!("{}/{}", c.vault, rel_in_vault)),
                urn_id: urn,
            })
        }
        v => Err(AppError::invalid(format!(
            "verdict must be confirm|reject|pin: {v}"
        ))),
    }
}

/// `resolve_conflict`: keep_a · keep_b · coexist · dismiss.
pub async fn resolve(
    app: &PgPool,
    kg: Option<&PgPool>,
    vault_root: &Path,
    runtime_dir: &Path,
    id: &str,
    resolution: &str,
) -> AppResult<Value> {
    let (a, b, state): (String, String, String) =
        sqlx::query_as("SELECT a, b, state FROM knowledge_checks WHERE id = $1")
            .bind(id)
            .fetch_optional(app)
            .await
            .map_err(db_err)?
            .ok_or_else(|| AppError::not_found(format!("conflict {id}")))?;
    if state == "resolved" {
        return Err(AppError::conflict("conflict already resolved"));
    }
    let cand = a.strip_prefix("cand:").map(str::to_string);
    let verdict = match resolution {
        "keep_a" => {
            if let Some(c) = &cand {
                sqlx::query("UPDATE knowledge_candidates SET supersedes = $2, status = 'candidate' WHERE id = $1").bind(c).bind(&b).execute(app).await.map_err(db_err)?;
            }
            if let (Some(kg), None) = (kg, &cand) {
                // 노드 ↔ 노드: b 를 deprecated
                if let Some(p) =
                    sqlx::query_scalar::<_, Option<String>>("SELECT path FROM nodes WHERE key = $1")
                        .bind(&b)
                        .fetch_optional(kg)
                        .await
                        .map_err(db_err)?
                        .flatten()
                {
                    tting_os_vault::write::update_frontmatter(vault_root, &p, |m| {
                        m.insert(ys("status"), ys("deprecated"));
                    })?;
                }
            }
            "supersede"
        }
        "keep_b" => {
            if let Some(c) = &cand {
                sqlx::query("UPDATE knowledge_candidates SET status = 'rejected', decided_at = now(), decided_by = 'human' WHERE id = $1").bind(c).execute(app).await.map_err(db_err)?;
            }
            "contradict"
        }
        "coexist" => {
            if let Some(c) = &cand {
                sqlx::query("UPDATE knowledge_candidates SET status = 'candidate' WHERE id = $1 AND status = 'disputed'").bind(c).execute(app).await.map_err(db_err)?;
            }
            "scoped_coexist"
        }
        "dismiss" => {
            if let Some(c) = &cand {
                sqlx::query("UPDATE knowledge_candidates SET status = 'candidate' WHERE id = $1 AND status = 'disputed'").bind(c).execute(app).await.map_err(db_err)?;
            }
            "unrelated"
        }
        r => {
            return Err(AppError::invalid(format!(
                "resolution must be keep_a|keep_b|coexist|dismiss: {r}"
            )));
        }
    };
    sqlx::query("UPDATE knowledge_checks SET state = 'resolved', verdict = $2, resolution = $3, resolved_at = now() WHERE id = $1")
        .bind(id)
        .bind(verdict)
        .bind(resolution)
        .execute(app)
        .await
        .map_err(db_err)?;
    let tv = match verdict {
        "scoped_coexist" => "scoped_coexist",
        "supersede" => "superseded",
        "contradict" => "rejected",
        _ => "candidate",
    };
    let subject = if verdict == "supersede" { &b } else { &a };
    record_truth(
        app,
        runtime_dir,
        subject,
        tv,
        "human",
        Some(resolution),
        Some(if subject == &a { &b } else { &a }),
    )
    .await?;
    Ok(json!({"id": id, "resolution": resolution, "verdict": verdict}))
}

/// Today 의 Check 칸: 후보 + 사람 판정이 필요한 충돌.
pub async fn pending(app: &PgPool) -> AppResult<Value> {
    let cands: Vec<Candidate> = sqlx::query_as(&format!(
        "SELECT {CAND_COLS} FROM knowledge_candidates WHERE status IN ('candidate','disputed') AND (expires_at IS NULL OR expires_at > now()) ORDER BY created_at DESC LIMIT 100"
    ))
    .fetch_all(app)
    .await
    .map_err(db_err)?;
    let conflicts: Vec<(String, String, String, String, i32, Option<String>, Option<f32>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, a, b, verdict, stage, reason, confidence, created_at FROM knowledge_checks WHERE state = 'open' AND stage = 3 ORDER BY created_at DESC LIMIT 100",
    )
    .fetch_all(app)
    .await
    .map_err(db_err)?;
    Ok(json!({
        "candidates": cands,
        "conflicts": conflicts.into_iter().map(|(id, a, b, v, s, r, c, at)| json!({"id": id, "a": a, "b": b, "verdict": v, "stage": s, "reason": r, "confidence": c, "created_at": at})).collect::<Vec<_>>(),
    }))
}

/// 단기 후보 GC — 만료된 short 후보는 아카이브(deprecated).
pub async fn gc(app: &PgPool) -> AppResult<u64> {
    let r = sqlx::query("UPDATE knowledge_candidates SET status = 'deprecated', decided_at = now(), decided_by = 'auto' WHERE tier = 'short' AND status = 'candidate' AND expires_at < now()")
        .execute(app)
        .await
        .map_err(db_err)?;
    Ok(r.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expiry_rules() {
        let c: DateTime<Utc> = "2026-12-01T00:00:00Z".parse().unwrap();
        let e1 = extend_expiry(c, None, c);
        assert_eq!(e1, c + Dur::days(21));
        let e2 = extend_expiry(c, Some(e1), c);
        assert_eq!(e2, c + Dur::days(28));
        assert_eq!(extend_expiry(c, Some(e2), c), c + Dur::days(28));
    }

    #[test]
    fn hash_normalizes() {
        assert_eq!(
            content_hash("fact", "A  b", Some("x:y.z"), Some("V")),
            content_hash("fact", "a b", Some("x:y.z"), Some("v"))
        );
        assert_ne!(
            content_hash("fact", "a", None, None),
            content_hash("rule", "a", None, None)
        );
    }
}
