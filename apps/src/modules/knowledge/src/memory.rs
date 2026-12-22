//! 후보 기억 수명주기 — remember · 업무 소식 가르기 · 3단 충돌 게이트 · 자동 저장 · resolve_conflict.
//!
//! short(14일, 링크당 +7일, 최대 28일) → long(OKF 파일) → pinned(최대 20건 / 2,000자).
//! 충돌이 없는 후보는 사람을 거치지 않고 저장하고, 충돌만 사람에게 묻는다.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Duration as Dur, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use serde_yaml::Mapping;
use tting_task_manager_base::hash::{sha256_hex, urn_id};
use tting_task_manager_base::ids::new_id;
use tting_task_manager_base::text::{clip, clip_line};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::Config;
use tting_task_manager_db::rusqlite::{Connection, OptionalExtension, Row, params};
use tting_task_manager_db::{Json, Ms, Store, db_err};
use tting_task_manager_index::Indexes;
use tting_task_manager_model::{JsonModel, LiveModel, ModelCall};
use tting_task_manager_search::trgm;

use crate::nodes::{self, KgNode};
use crate::ontology::TBox;
use crate::qualifiers::{QualCompat, judge_qualifier_compatibility};

pub(crate) const SHORT_DAYS: i64 = 14;
const LINK_DAYS: i64 = 7;
const MAX_SHORT_DAYS: i64 = 28;
const PIN_MAX: usize = 20;
const PIN_MAX_CHARS: usize = 2000;
const STAGE2_SIMILARITY: f64 = 0.45;
const STAGE2_MAX: usize = 3;
const PENDING_MAX: i64 = 100;
/// 사람이 확정하지 않고 저장한 지식의 `verified.by`. `human:` 이 아니라 더 새 사실이 자동으로 대체할 수 있다.
pub const AUTO_VERIFIED_BY: &str = "process:auto-save";
/// 수집해서 뽑은 후보의 출처. 저장하기 전에 업무 소식인지 가른다.
const COLLECTED: &str = "origin IN ('enrich', 'output')";
const OPEN_CHECK: &str = "SELECT 1 FROM knowledge_checks k WHERE k.a = 'cand:' || knowledge_candidates.id AND k.state = 'open'";
/// 버린 후보의 상태 (업무 밖 · 반려 · 보관). 버린 후보의 충돌은 묻지 않는다.
const DROPPED: &str = "('rejected', 'deprecated')";
const RELEVANCE_CLIP: usize = 400;
/// SQL 안의 지금 시각 (UTC 밀리초).
const NOW_MS: &str = "CAST(unixepoch('subsec') * 1000 AS INTEGER)";

/// 판정에 쓸 모델 이름 · 시간 제한. 시험은 `runner` 에 가짜를 끼운다.
#[derive(Clone)]
pub struct Judge {
    pub runner: Arc<dyn JsonModel>,
    pub model: String,
    pub timeout: Duration,
    pub language: String,
}

impl Judge {
    pub fn live(model: String, timeout: Duration, language: String) -> Self {
        Self {
            runner: Arc::new(LiveModel),
            model,
            timeout,
            language,
        }
    }

    pub async fn judge(&self, system: &str, input: &str, schema: &Value) -> AppResult<Value> {
        let call = ModelCall {
            model: &self.model,
            system,
            input,
            schema,
            timeout: self.timeout,
            language: &self.language,
        };
        Ok(self.runner.run(call).await?.value)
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
    pub kind: Option<String>,
    pub subject: Option<String>,
    pub topic: Option<String>,
    pub quote: Option<String>,
    pub source_url: Option<String>,
    pub source_ref: Option<String>,
    pub vault: Option<String>,
    pub origin: Option<String>,
    pub fact_key: Option<String>,
    pub value: Option<String>,
    pub qualifiers: Option<Value>,
    pub phenomenon_at: Option<String>,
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
    app: &Store,
    kg: Option<&Indexes>,
    cfg: &Config,
    tbox: &TBox,
    a: &RememberArgs,
    now: DateTime<Utc>,
) -> AppResult<RememberResult> {
    let text = tting_task_manager_scrub::scrub(a.text.trim());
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
    let title = clip(text.lines().next().unwrap_or(""), 120);
    let quals = a
        .qualifiers
        .clone()
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    let phen = a
        .phenomenon_at
        .as_deref()
        .and_then(tting_task_manager_vault::okf::parse_time);
    let hash = content_hash(&typ, &title, a.fact_key.as_deref(), a.value.as_deref());
    let mut sources = Vec::new();
    if a.source_url.is_some() || a.quote.is_some() || a.source_ref.is_some() {
        sources.push(json!({"resource": a.source_url.clone().or(a.source_ref.clone()), "quote": a.quote.as_deref().map(tting_task_manager_scrub::scrub), "ref": a.source_ref}));
    }
    let origin = a
        .origin
        .clone()
        .filter(|o| !o.is_empty())
        .unwrap_or_else(|| "remember".into());

    // 1-a) 같은 content_hash → 출처 병합 + 링크 연장
    let merged = {
        let (hash, vault) = (hash.clone(), vault.clone());
        let sources = sources.clone();
        app.write(move |tx| {
            let dup = tx
                .query_row(
                    "SELECT id, created_at, expires_at, sources, tier FROM knowledge_candidates
                      WHERE content_hash = ?1 AND vault = ?2 AND status IN ('candidate', 'disputed', 'confirmed')
                      ORDER BY created_at LIMIT 1",
                    params![hash, vault],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, Ms>(1)?.0,
                            r.get::<_, Option<Ms>>(2)?.map(|m| m.0),
                            r.get::<_, Json<Vec<Value>>>(3)?.0,
                            r.get::<_, String>(4)?,
                        ))
                    },
                )
                .optional()
                .map_err(db_err)?;
            let Some((id, created, exp, mut merged, tier)) = dup else {
                return Ok(None);
            };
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
            tx.execute(
                "UPDATE knowledge_candidates SET sources = ?2, links = links + 1, expires_at = ?3 WHERE id = ?1",
                params![id, Json(&merged), new_exp.map(Ms)],
            )
            .map_err(db_err)?;
            Ok(Some((id, new_exp)))
        })
        .await?
    };
    if let Some((id, expires_at)) = merged {
        return Ok(RememberResult {
            id,
            status: "merged".into(),
            stage1: vec!["same_content_hash".into()],
            expires_at,
        });
    }

    let id = new_id();
    let cref = format!("cand:{id}");
    let screened = match kg {
        Some(kg) => screen(
            kg,
            tbox,
            &Probe {
                cref: &cref,
                vault: &vault,
                typ: &typ,
                title: &title,
                fact_key: a.fact_key.as_deref(),
                value: a.value.as_deref(),
                qualifiers: &quals,
                at: phen.unwrap_or(now),
            },
        )?,
        None => Screen::default(),
    };
    if let Some(key) = screened.duplicate_of {
        // 이미 확정된 같은 사실 → 후보를 만들지 않는다
        return Ok(RememberResult {
            id: key.clone(),
            status: "merged".into(),
            stage1: vec![format!("duplicate_of:{key}")],
            expires_at: None,
        });
    }
    let Screen {
        stage1,
        disputed,
        supersedes,
        checks,
        ..
    } = screened;
    let status = if disputed { "disputed" } else { "candidate" }.to_string();
    let expires = now + Dur::days(SHORT_DAYS);
    let row = NewCandidate {
        id: id.clone(),
        vault,
        bundle: bundle.into(),
        typ,
        title,
        body: text,
        topic,
        person,
        fact_key: a.fact_key.clone(),
        value: a.value.clone(),
        qualifiers: quals,
        phenomenon_at: phen,
        sources,
        status: status.clone(),
        content_hash: hash,
        origin,
        origin_ref: a.source_ref.clone(),
        expires_at: expires,
        quote: a.quote.as_deref().map(tting_task_manager_scrub::scrub),
        relations: a
            .relations
            .clone()
            .filter(Value::is_array)
            .unwrap_or_else(|| json!([])),
        supersedes,
    };
    app.write(move |tx| {
        tx.execute(
            "INSERT INTO knowledge_candidates (id, vault, bundle, type, title, body, topic, person, fact_key, value, qualifiers, phenomenon_at,
                sources, tier, status, content_hash, origin, origin_ref, expires_at, quote, relations, supersedes)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,'short',?14,?15,?16,?17,?18,?19,?20,?21)",
            params![
                row.id, row.vault, row.bundle, row.typ, row.title, row.body, row.topic, row.person, row.fact_key,
                row.value, Json(&row.qualifiers), row.phenomenon_at.map(Ms), Json(&row.sources), row.status,
                row.content_hash, row.origin, row.origin_ref, Ms(row.expires_at), row.quote, Json(&row.relations),
                row.supersedes
            ],
        )
        .map_err(db_err)?;
        for c in &checks {
            insert_check(tx, c)?;
        }
        Ok(())
    })
    .await?;
    Ok(RememberResult {
        id,
        status,
        stage1,
        expires_at: Some(expires),
    })
}

/// 확정 지식과 견줄 진술 하나.
struct Probe<'a> {
    cref: &'a str,
    vault: &'a str,
    typ: &'a str,
    title: &'a str,
    fact_key: Option<&'a str>,
    value: Option<&'a str>,
    qualifiers: &'a Value,
    at: DateTime<Utc>,
}

/// 1단(자동) 게이트의 결과. `checks` 의 열린 `pending` 은 2단 판정 모델이 가른다.
#[derive(Default)]
struct Screen {
    stage1: Vec<String>,
    disputed: bool,
    supersedes: Option<String>,
    checks: Vec<Check>,
    duplicate_of: Option<String>,
}

fn screen(kg: &Indexes, tbox: &TBox, p: &Probe<'_>) -> AppResult<Screen> {
    let mut out = Screen::default();
    // 1-b) 같은 fact_key 의 확정 지식
    if let Some(fk) = p.fact_key {
        let rows: Vec<KgNode> = kg
            .graph
            .read(|c| {
                nodes::query(
                    c,
                    "kind = 'concept' AND json_extract(attrs, '$.fact_key') = ?1 AND json_extract(attrs, '$.vault') = ?2",
                    [fk, p.vault],
                )
            })?
            .into_iter()
            .filter(|n| n.status.as_deref() != Some("deprecated"))
            .collect();
        for n in rows {
            let fm = &n.frontmatter;
            let same_value = fm.get("value").map(|v| {
                norm(
                    &v.as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| v.to_string()),
                )
            }) == p.value.map(norm);
            let key = n.key.clone();
            match judge_qualifier_compatibility(p.qualifiers, &n.qualifiers) {
                QualCompat::ScopedCoexist => {
                    out.stage1.push(format!("scoped_coexist:{key}"));
                    out.checks.push(Check::new(
                        p.cref,
                        key,
                        "scoped_coexist",
                        1,
                        "resolved",
                        "Qualifier 범위가 달라 공존",
                    ));
                }
                QualCompat::Same if same_value => {
                    out.duplicate_of = Some(key);
                    return Ok(out);
                }
                QualCompat::Same => {
                    let human = fm
                        .pointer("/verified/by")
                        .and_then(Value::as_str)
                        .is_some_and(|b| b.starts_with("human:"));
                    let newer = n.ts().is_none_or(|o| p.at > o);
                    if newer && !human {
                        out.stage1.push(format!("supersede:{key}"));
                        out.supersedes = Some(key.clone());
                        out.checks.push(Check::new(
                            p.cref,
                            key,
                            "supersede",
                            1,
                            "resolved",
                            "같은 fact_key·qualifiers 의 더 최신 사실 → 자동 대체",
                        ));
                    } else if human {
                        out.stage1.push(format!("human_protected:{key}"));
                        out.disputed = true;
                        out.checks.push(Check::new(
                            p.cref,
                            key,
                            "contradict",
                            3,
                            "open",
                            "사람이 확정한 지식은 자동으로 덮어쓰지 않습니다",
                        ));
                    } else {
                        out.stage1.push(format!("older_than:{key}"));
                        out.checks.push(Check::new(
                            p.cref,
                            key,
                            "pending",
                            2,
                            "open",
                            "더 오래된 시점의 다른 값",
                        ));
                    }
                }
            }
        }
    }
    // 2단 의심 쌍: 제목이 비슷한 같은 vault 의 진술
    if tbox.is_claim(p.typ) {
        let taken: Vec<String> = out.checks.iter().map(|c| c.b.clone()).collect();
        let mut sim: Vec<(f64, String)> = kg
            .graph
            .read(|c| {
                nodes::query(
                    c,
                    "kind = 'concept' AND json_extract(attrs, '$.vault') = ?1",
                    [p.vault],
                )
            })?
            .into_iter()
            .filter(|n| n.status.as_deref() != Some("deprecated"))
            .filter(|n| n.typ.as_deref().is_some_and(|t| tbox.is_claim(t)))
            .filter(|n| !taken.contains(&n.key))
            .map(|n| {
                (
                    trgm::similarity(n.title.as_deref().unwrap_or_default(), p.title),
                    n.key,
                )
            })
            .filter(|(s, _)| *s > STAGE2_SIMILARITY)
            .collect();
        sim.sort_by(|x, y| {
            y.0.partial_cmp(&x.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(x.1.cmp(&y.1))
        });
        for (_, k) in sim.into_iter().take(STAGE2_MAX) {
            out.checks.push(Check::new(
                p.cref,
                k,
                "pending",
                2,
                "open",
                "제목이 비슷한 확정 진술",
            ));
        }
    }
    Ok(out)
}

/// 판정 한 쌍 (a, b, 판정, 단계, 상태, 이유).
struct Check {
    a: String,
    b: String,
    verdict: &'static str,
    stage: i64,
    state: &'static str,
    reason: &'static str,
}

impl Check {
    fn new(
        a: &str,
        b: String,
        verdict: &'static str,
        stage: i64,
        state: &'static str,
        reason: &'static str,
    ) -> Self {
        Self {
            a: a.to_string(),
            b,
            verdict,
            stage,
            state,
            reason,
        }
    }
}

fn insert_check(c: &Connection, k: &Check) -> AppResult<()> {
    c.execute(
        &format!(
            "INSERT INTO knowledge_checks (id, a, b, verdict, stage, state, reason, resolved_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, CASE WHEN ?6 = 'resolved' THEN {NOW_MS} END)
             ON CONFLICT (a, b) DO NOTHING"
        ),
        params![
            format!("chk_{}", new_id()),
            k.a,
            k.b,
            k.verdict,
            k.stage,
            k.state,
            k.reason
        ],
    )
    .map_err(db_err)?;
    Ok(())
}

struct NewCandidate {
    id: String,
    vault: String,
    bundle: String,
    typ: String,
    title: String,
    body: String,
    topic: Option<String>,
    person: Option<String>,
    fact_key: Option<String>,
    value: Option<String>,
    qualifiers: Value,
    phenomenon_at: Option<DateTime<Utc>>,
    sources: Vec<Value>,
    status: String,
    content_hash: String,
    origin: String,
    origin_ref: Option<String>,
    expires_at: DateTime<Utc>,
    quote: Option<String>,
    relations: Value,
    supersedes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub id: String,
    pub vault: String,
    pub bundle: String,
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
    pub links: i64,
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

pub(crate) const CAND_COLS: &str = "id, vault, bundle, type, title, body, topic, person, fact_key, value, qualifiers, phenomenon_at, sources, tier, status, links,
  origin, origin_ref, expires_at, file_path, created_at, decided_at, decided_by, quote, urn_id, relations, supersedes";

fn ms(r: &Row<'_>, i: usize) -> tting_task_manager_db::rusqlite::Result<Option<DateTime<Utc>>> {
    Ok(r.get::<_, Option<Ms>>(i)?.map(|m| m.0))
}

pub(crate) fn cand_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Candidate> {
    Ok(Candidate {
        id: r.get(0)?,
        vault: r.get(1)?,
        bundle: r.get(2)?,
        typ: r.get(3)?,
        title: r.get(4)?,
        body: r.get(5)?,
        topic: r.get(6)?,
        person: r.get(7)?,
        fact_key: r.get(8)?,
        value: r.get(9)?,
        qualifiers: r.get::<_, Json<Value>>(10)?.0,
        phenomenon_at: ms(r, 11)?,
        sources: r.get::<_, Json<Value>>(12)?.0,
        tier: r.get(13)?,
        status: r.get(14)?,
        links: r.get(15)?,
        origin: r.get(16)?,
        origin_ref: r.get(17)?,
        expires_at: ms(r, 18)?,
        file_path: r.get(19)?,
        created_at: r.get::<_, Ms>(20)?.0,
        decided_at: ms(r, 21)?,
        decided_by: r.get(22)?,
        quote: r.get(23)?,
        urn_id: r.get(24)?,
        relations: r.get::<_, Json<Value>>(25)?.0,
        supersedes: r.get(26)?,
    })
}

pub(crate) fn candidates_where(
    c: &Connection,
    where_sql: &str,
    p: impl tting_task_manager_db::rusqlite::Params,
) -> AppResult<Vec<Candidate>> {
    let sql = format!("SELECT {CAND_COLS} FROM knowledge_candidates WHERE {where_sql}");
    let mut st = c.prepare_cached(&sql).map_err(db_err)?;
    let rows = st.query_map(p, cand_row).map_err(db_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
}

pub async fn get_candidate(app: &Store, id: &str) -> AppResult<Candidate> {
    let id = id.to_string();
    app.read(move |c| {
        candidates_where(c, "id = ?1", [&id])?
            .pop()
            .ok_or_else(|| AppError::not_found(format!("candidate {id}")))
    })
    .await
}

/// 한 문장 쓰기 (바뀐 행 수).
async fn exec(app: &Store, sql: String, args: Vec<Value>) -> AppResult<usize> {
    app.write(move |tx| {
        let params: Vec<SqlArg> = args.into_iter().map(SqlArg).collect();
        tx.execute(
            &sql,
            tting_task_manager_db::rusqlite::params_from_iter(params.iter()),
        )
        .map_err(db_err)
    })
    .await
}

/// JSON 값을 SQLite 값으로: 글 · 수 · 참거짓 · null.
struct SqlArg(Value);

impl tting_task_manager_db::rusqlite::ToSql for SqlArg {
    fn to_sql(
        &self,
        a: tting_task_manager_db::rusqlite::types::Assign,
    ) -> tting_task_manager_db::rusqlite::Result<()> {
        match &self.0 {
            Value::Null => a.assign_null(),
            Value::Bool(b) => a.assign_int(*b as i64),
            Value::Number(n) => match n.as_i64() {
                Some(i) => a.assign_int(i),
                None => a.assign_real(n.as_f64().unwrap_or_default()),
            },
            Value::String(s) => a.assign_transient_text(s),
            other => a.assign_transient_text(other.to_string()),
        }
    }
}

async fn record_truth(
    app: &Store,
    runtime_dir: &Path,
    subject: &str,
    verdict: &str,
    by: &str,
    reason: Option<&str>,
    other: Option<&str>,
) -> AppResult<()> {
    let row = json!({"subject": subject, "verdict": verdict, "decided_by": by, "reason": reason, "other": other});
    let args = row.clone();
    let (id, at): (i64, DateTime<Utc>) = app
        .write(move |tx| {
            tx.query_row(
                "INSERT INTO truth_judgments (subject, verdict, decided_by, reason, other) VALUES (?1, ?2, ?3, ?4, ?5) RETURNING id, at",
                params![
                    args["subject"].as_str(),
                    args["verdict"].as_str(),
                    args["decided_by"].as_str(),
                    args["reason"].as_str(),
                    args["other"].as_str()
                ],
                |r| Ok((r.get(0)?, r.get::<_, Ms>(1)?.0)),
            )
            .map_err(db_err)
        })
        .await?;
    let mut row = row;
    row["id"] = json!(id);
    row["at"] = json!(at);
    crate::meta::append_judgment(runtime_dir, &row);
    Ok(())
}

async fn resolve_unrelated(app: &Store, chk: &str, reason: &str) -> AppResult<()> {
    exec(
        app,
        format!("UPDATE knowledge_checks SET state = 'resolved', verdict = 'unrelated', resolved_at = {NOW_MS}, reason = ?2 WHERE id = ?1"),
        vec![json!(chk), json!(reason)],
    )
    .await
    .map(drop)
}

/// 열린 2단 판정을 최대 `max` 건 처리한다. 처리 건수.
pub async fn judge_pending(
    app: &Store,
    kg: &Indexes,
    vault_root: &Path,
    runtime_dir: &Path,
    judge: &Judge,
    system: &str,
    max: i64,
) -> AppResult<usize> {
    let rows: Vec<(String, String, String)> = app
        .read(move |c| {
            let mut st = c
                .prepare_cached(
                    "SELECT id, a, b FROM knowledge_checks WHERE stage = 2 AND verdict = 'pending' AND state = 'open' ORDER BY created_at LIMIT ?1",
                )
                .map_err(db_err)?;
            let rows = st
                .query_map([max], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(db_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
        })
        .await?;
    let mut n = 0;
    for (chk, a, b) in rows {
        let Some(cid) = a.strip_prefix("cand:") else {
            continue;
        };
        let cand = match get_candidate(app, cid).await {
            Ok(c) => c,
            Err(_) => {
                resolve_unrelated(app, &chk, "후보 없음").await?;
                continue;
            }
        };
        if is_dropped(app, cid).await? {
            resolve_unrelated(app, &chk, "버린 후보").await?;
            continue;
        }
        let Some(other) = nodes::get(&kg.graph, &b)? else {
            resolve_unrelated(app, &chk, "대상 노드 없음").await?;
            continue;
        };
        let ofm = &other.frontmatter;
        let obody = other
            .path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(vault_root.join(p)).ok())
            .map(|t| clip(tting_task_manager_vault::fm::split(&t).1, 1500))
            .unwrap_or_default();
        let input = json!({
            "a": {"type": cand.typ, "title": cand.title, "body": clip(&cand.body, 1500), "fact_key": cand.fact_key, "value": cand.value, "qualifiers": cand.qualifiers, "phenomenon_at": cand.phenomenon_at},
            "b": {"type": other.typ, "title": other.title, "body": obody, "fact_key": ofm.get("fact_key"), "value": ofm.get("value"), "qualifiers": other.qualifiers, "phenomenon_at": ofm.pointer("/time/phenomenon_at")},
        });
        let out = judge
            .judge(
                system,
                &tting_task_manager_scrub::scrub(&input.to_string()),
                &crate::schema::CONFLICT,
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
        let (stage, state, v) = match verdict.as_str() {
            "contradict" => (3, "open", "contradict"),
            "supersede" if human => (3, "open", "supersede"),
            "supersede" => (2, "resolved", "supersede"),
            "duplicate" => (2, "resolved", "duplicate"),
            "scoped_coexist" => (2, "resolved", "scoped_coexist"),
            _ => (2, "resolved", "unrelated"),
        };
        exec(
            app,
            format!("UPDATE knowledge_checks SET verdict = ?2, stage = ?3, state = ?4, reason = ?5, confidence = ?6,
               resolved_at = CASE WHEN ?4 = 'resolved' THEN {NOW_MS} END WHERE id = ?1"),
            vec![json!(chk), json!(v), json!(stage), json!(state), json!(reason), json!(conf)],
        )
        .await?;
        match v {
            "contradict" => {
                exec(
                    app,
                    "UPDATE knowledge_candidates SET status = 'disputed' WHERE id = ?1 AND status = 'candidate'".into(),
                    vec![json!(cid)],
                )
                .await?;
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
                exec(
                    app,
                    "UPDATE knowledge_candidates SET supersedes = coalesce(supersedes, ?2) WHERE id = ?1".into(),
                    vec![json!(cid), json!(b)],
                )
                .await?;
            }
            "duplicate" => {
                // 이미 저장된 지식을 다시 적은 것은 새 문서로 쓰지 않는다
                exec(
                    app,
                    format!("UPDATE knowledge_candidates SET status = 'deprecated', decided_at = {NOW_MS}, decided_by = 'auto'
                       WHERE id = ?1 AND status = 'candidate'"),
                    vec![json!(cid)],
                )
                .await?;
                record_truth(
                    app,
                    runtime_dir,
                    &a,
                    "deprecated",
                    "judge",
                    Some(&reason),
                    Some(&b),
                )
                .await?;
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
    let desc = clip_line(&c.body, 200);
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
    let phen = tting_task_manager_vault::kst_iso(c.phenomenon_at.unwrap_or(c.created_at));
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
    let created = tting_task_manager_vault::kst_iso(c.created_at);
    let mut g = Mapping::new();
    g.insert(ys("by"), ys(&tting_task_manager_vault::generated_by()));
    g.insert(ys("at"), ys(&created));
    m.insert(ys("generated"), serde_yaml::Value::Mapping(g));
    let mut v = Mapping::new();
    v.insert(ys("by"), ys(verified_by));
    v.insert(ys("at"), ys(now_iso));
    m.insert(ys("verified"), serde_yaml::Value::Mapping(v));
    m
}

/// pinned 상한 확인 (kg pinned 노드 + pinned 후보).
async fn check_pin_cap(app: &Store, kg: Option<&Indexes>, extra: &Candidate) -> AppResult<()> {
    let mut items: Vec<String> = app
        .read(|c| {
            let mut st = c
                .prepare_cached(
                    "SELECT title || ' ' || body FROM knowledge_candidates WHERE tier = 'pinned' AND status = 'confirmed' AND file_path IS NULL",
                )
                .map_err(db_err)?;
            let rows = st.query_map([], |r| r.get(0)).map_err(db_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
        })
        .await?;
    if let Some(kg) = kg {
        items.extend(
            nodes::of_kind(&kg.graph, "concept")?
                .into_iter()
                .filter(|n| n.pinned)
                .map(|n| {
                    format!(
                        "{} {}",
                        n.title.unwrap_or_default(),
                        n.description.unwrap_or_default()
                    )
                }),
        );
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
    pub app: &'a Store,
    pub kg: Option<&'a Indexes>,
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
            exec(
                rc.app,
                format!("UPDATE knowledge_candidates SET status = 'rejected', decided_at = {NOW_MS}, decided_by = 'human' WHERE id = ?1"),
                vec![json!(id)],
            )
            .await?;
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
                    tting_task_manager_vault::write::update_frontmatter(
                        rc.vault_root,
                        &format!("{}/{}", c.vault, p),
                        |m| {
                            m.insert(ys("pinned"), serde_yaml::Value::Bool(true));
                        },
                    )?;
                }
                exec(
                    rc.app,
                    "UPDATE knowledge_candidates SET tier = 'pinned' WHERE id = ?1".into(),
                    vec![json!(id)],
                )
                .await?;
                return Ok(ReviewResult {
                    id: id.into(),
                    status: "confirmed".into(),
                    file_path: c.file_path,
                    urn_id: c.urn_id,
                });
            }
            confirm(rc, &c, pin, "human").await
        }
        v => Err(AppError::invalid(format!(
            "verdict must be confirm|reject|pin: {v}"
        ))),
    }
}

/// 후보를 vault 의 OKF 파일로 쓰고 확정한다. `by` 는 `human` 또는 `auto`.
async fn confirm(
    rc: &ReviewCtx<'_>,
    c: &Candidate,
    pin: bool,
    by: &str,
) -> AppResult<ReviewResult> {
    let id = c.id.as_str();
    let mut sup_to: Option<String> = None;
    let mut sup_path: Option<String> = None;
    if let (Some(k), Some(kg)) = (&c.supersedes, rc.kg)
        && let Some(n) = nodes::get(&kg.graph, k)?
    {
        sup_to = n.urn_id;
        sup_path = n.path;
    }
    let date = &rc.now_iso[..10];
    let slug_base = tting_task_manager_vault::write::slugify(&c.title);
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
        c,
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
            .map(tting_task_manager_vault::write::slugify)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "general".into())
    };
    let body = format!("{}\n", c.body.trim());
    let rel = tting_task_manager_vault::write::write_concept(
        rc.vault_root,
        &tting_task_manager_vault::write::NewConcept {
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
        let r = tting_task_manager_vault::write::update_frontmatter(rc.vault_root, &p, |m| {
            m.insert(ys("status"), ys("deprecated"));
            m.insert(ys("rank"), ys("deprecated"));
        });
        if let Err(e) = r {
            tracing::warn!(path = %p, error = %e, "mark superseded statement deprecated failed");
        }
    }
    let urn = tting_task_manager_vault::fm::get_str(&fm, "urn_id");
    exec(
        rc.app,
        format!("UPDATE knowledge_candidates SET status = 'confirmed', tier = ?2, file_path = ?3, urn_id = ?4,
           decided_at = {NOW_MS}, decided_by = ?5, expires_at = NULL WHERE id = ?1"),
        vec![json!(id), json!(if pin { "pinned" } else { "long" }), json!(rel), json!(urn), json!(by)],
    )
    .await?;
    record_truth(
        rc.app,
        rc.runtime_dir,
        &format!("cand:{id}"),
        "confirmed",
        by,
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
            by,
            Some("새 진술로 대체"),
            urn.as_deref(),
        )
        .await?;
    }
    Ok(ReviewResult {
        id: id.into(),
        status: "confirmed".into(),
        file_path: Some(format!("{}/{rel}", c.vault)),
        urn_id: urn,
    })
}

/// `resolve_conflict`: keep_a · keep_b · coexist · dismiss. 남긴 후보는 사람이 본 것이라 바로 저장한다.
pub async fn resolve(rc: &ReviewCtx<'_>, id: &str, resolution: &str) -> AppResult<Value> {
    let app = rc.app;
    let key = id.to_string();
    let (a, b, state): (String, String, String) = app
        .read(move |c| {
            c.query_row(
                "SELECT a, b, state FROM knowledge_checks WHERE id = ?1",
                [&key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| AppError::not_found(format!("conflict {key}")))
        })
        .await?;
    if state == "resolved" {
        return Err(AppError::conflict("conflict already resolved"));
    }
    let cand = a.strip_prefix("cand:").map(str::to_string);
    if let Some(c) = &cand
        && ["keep_a", "keep_b", "coexist", "dismiss"].contains(&resolution)
        && is_dropped(app, c).await?
    {
        // 이미 버린 후보는 되살리지 않고 판정만 닫는다
        resolve_unrelated(app, id, "버린 후보").await?;
        return Ok(
            json!({"id": id, "resolution": resolution, "verdict": "unrelated", "file_path": null}),
        );
    }
    let reopen = "UPDATE knowledge_candidates SET status = 'candidate' WHERE id = ?1 AND status = 'disputed'";
    let verdict = match resolution {
        "keep_a" => {
            if let Some(c) = &cand {
                exec(
                    app,
                    "UPDATE knowledge_candidates SET supersedes = ?2, status = 'candidate' WHERE id = ?1".into(),
                    vec![json!(c), json!(b)],
                )
                .await?;
            }
            if let (Some(kg), None) = (rc.kg, &cand)
                && let Some(p) = nodes::get(&kg.graph, &b)?.and_then(|n| n.path)
            {
                // 노드 ↔ 노드: b 를 deprecated
                tting_task_manager_vault::write::update_frontmatter(rc.vault_root, &p, |m| {
                    m.insert(ys("status"), ys("deprecated"));
                })?;
            }
            "supersede"
        }
        "keep_b" => {
            if let Some(c) = &cand {
                exec(
                    app,
                    format!("UPDATE knowledge_candidates SET status = 'rejected', decided_at = {NOW_MS}, decided_by = 'human' WHERE id = ?1"),
                    vec![json!(c)],
                )
                .await?;
            }
            "contradict"
        }
        "coexist" | "dismiss" => {
            if let Some(c) = &cand {
                exec(app, reopen.into(), vec![json!(c)]).await?;
            }
            if resolution == "coexist" {
                "scoped_coexist"
            } else {
                "unrelated"
            }
        }
        r => {
            return Err(AppError::invalid(format!(
                "resolution must be keep_a|keep_b|coexist|dismiss: {r}"
            )));
        }
    };
    exec(
        app,
        format!("UPDATE knowledge_checks SET state = 'resolved', verdict = ?2, resolution = ?3, resolved_at = {NOW_MS} WHERE id = ?1"),
        vec![json!(id), json!(verdict), json!(resolution)],
    )
    .await?;
    let tv = match verdict {
        "scoped_coexist" => "scoped_coexist",
        "supersede" => "superseded",
        "contradict" => "rejected",
        _ => "candidate",
    };
    let subject = if verdict == "supersede" { &b } else { &a };
    record_truth(
        app,
        rc.runtime_dir,
        subject,
        tv,
        "human",
        Some(resolution),
        Some(if subject == &a { &b } else { &a }),
    )
    .await?;
    let mut saved = None;
    if let Some(c) = cand.filter(|_| resolution != "keep_b") {
        let c = get_candidate(app, &c).await?;
        if c.status == "candidate" && !has_open_check(app, &c.id).await? {
            saved = confirm(rc, &c, false, "human").await?.file_path;
        }
    }
    Ok(json!({"id": id, "resolution": resolution, "verdict": verdict, "file_path": saved}))
}

/// 후보를 이미 버렸는가 (업무 밖 · 반려 · 보관). 없는 후보는 `false`.
async fn is_dropped(app: &Store, id: &str) -> AppResult<bool> {
    let id = id.to_string();
    app.read(move |c| {
        c.query_row(
            &format!("SELECT EXISTS (SELECT 1 FROM knowledge_candidates WHERE id = ?1 AND status IN {DROPPED})"),
            [&id],
            |r| r.get(0),
        )
        .map_err(db_err)
    })
    .await
}

async fn has_open_check(app: &Store, id: &str) -> AppResult<bool> {
    let a = format!("cand:{id}");
    app.read(move |c| {
        c.query_row(
            "SELECT EXISTS (SELECT 1 FROM knowledge_checks WHERE a = ?1 AND state = 'open')",
            [&a],
            |r| r.get(0),
        )
        .map_err(db_err)
    })
    .await
}

/// 수집해서 뽑은 후보가 업무 소식인지 가른다. 업무 밖 · 회사생활 규율은 저장하지 않고 버린다. 가른 수.
/// 사람이 정한 지식과 어긋나 다투는 후보도 가른다 — 버리면 그 충돌도 묻지 않고 닫는다.
pub async fn sort_relevance(
    app: &Store,
    runtime_dir: &Path,
    judge: &Judge,
    system: &str,
    max: i64,
) -> AppResult<usize> {
    let cands = app
        .read(move |c| {
            candidates_where(
                c,
                &format!("status IN ('candidate', 'disputed') AND relevance IS NULL AND {COLLECTED} ORDER BY created_at LIMIT ?1"),
                [max],
            )
        })
        .await?;
    if cands.is_empty() {
        return Ok(0);
    }
    let items: Vec<Value> = cands
        .iter()
        .enumerate()
        .map(|(i, c)| {
            json!({"i": i, "type": c.typ, "title": c.title, "body": clip(&c.body, RELEVANCE_CLIP),
                "quote": c.quote.as_deref().map(|q| clip(q, RELEVANCE_CLIP))})
        })
        .collect();
    let out = judge
        .judge(
            system,
            &tting_task_manager_scrub::scrub(&json!({"items": items}).to_string()),
            &crate::schema::RELEVANCE,
        )
        .await?;
    let mut n = 0;
    for v in out
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(c) = v
            .get("i")
            .and_then(Value::as_u64)
            .and_then(|i| cands.get(i as usize))
        else {
            continue;
        };
        let Some(rel) = v
            .get("relevance")
            .and_then(Value::as_str)
            .filter(|r| crate::schema::RELEVANCES.contains(r))
        else {
            continue;
        };
        if rel == "work" {
            exec(
                app,
                "UPDATE knowledge_candidates SET relevance = 'work' WHERE id = ?1 AND relevance IS NULL".into(),
                vec![json!(c.id)],
            )
            .await?;
        } else {
            let dropped = exec(
                app,
                format!("UPDATE knowledge_candidates SET relevance = ?2, status = 'rejected', decided_at = {NOW_MS}, decided_by = 'auto'
                   WHERE id = ?1 AND status IN ('candidate', 'disputed') AND relevance IS NULL"),
                vec![json!(c.id), json!(rel)],
            )
            .await?;
            if dropped > 0 {
                exec(
                    app,
                    format!("UPDATE knowledge_checks SET state = 'resolved', verdict = 'unrelated', resolved_at = {NOW_MS}, reason = ?2
                       WHERE a = 'cand:' || ?1 AND state = 'open'"),
                    vec![json!(c.id), json!(rel)],
                )
                .await?;
                record_truth(
                    app,
                    runtime_dir,
                    &format!("cand:{}", c.id),
                    "rejected",
                    "judge",
                    Some(rel),
                    None,
                )
                .await?;
            }
        }
        n += 1;
    }
    Ok(n)
}

/// 저장할 수 있는 후보: 업무 소식이고 열린 판정이 없다. 오래된 것부터.
async fn ready(app: &Store, max: i64) -> AppResult<Vec<Candidate>> {
    app.read(move |c| {
        candidates_where(
            c,
            &format!("status = 'candidate' AND (relevance = 'work' OR NOT {COLLECTED}) AND NOT EXISTS ({OPEN_CHECK})
               ORDER BY created_at, rowid LIMIT ?1"),
            [max],
        )
    })
    .await
}

/// 같은 회차에 저장한 `a` 와 `b` 가 서로 충돌할 수 있는가. 그렇다면 `b` 는 `a` 가 kg 에 들어간 다음 회차에 견준다.
fn may_collide(tbox: &TBox, a: &Candidate, b: &Candidate) -> bool {
    a.vault == b.vault
        && ((a.fact_key.is_some() && a.fact_key == b.fact_key)
            || (tbox.is_claim(&a.typ)
                && tbox.is_claim(&b.typ)
                && trgm::similarity(&a.title, &b.title) > STAGE2_SIMILARITY))
}

/// 후보가 생긴 뒤 확정된 지식과 다시 견준다. 걸리는 것이 없으면 `true`.
async fn rescreen(app: &Store, kg: &Indexes, tbox: &TBox, c: &Candidate) -> AppResult<bool> {
    let cref = format!("cand:{}", c.id);
    let s = screen(
        kg,
        tbox,
        &Probe {
            cref: &cref,
            vault: &c.vault,
            typ: &c.typ,
            title: &c.title,
            fact_key: c.fact_key.as_deref(),
            value: c.value.as_deref(),
            qualifiers: &c.qualifiers,
            at: c.phenomenon_at.unwrap_or(c.created_at),
        },
    )?;
    let id = c.id.clone();
    app.write(move |tx| {
        if s.duplicate_of.is_some() {
            tx.execute(
                &format!("UPDATE knowledge_candidates SET status = 'deprecated', decided_at = {NOW_MS}, decided_by = 'auto' WHERE id = ?1"),
                [&id],
            )
            .map_err(db_err)?;
            return Ok(false);
        }
        for k in &s.checks {
            insert_check(tx, k)?;
        }
        // 사람이 이미 답한 쌍은 `insert_check` 가 건드리지 않는다. 그 답을 뒤집지 않게 판정 표에 남은 것만 따른다.
        tx.execute(
            "UPDATE knowledge_candidates SET
                supersedes = coalesce(supersedes, (SELECT k.b FROM knowledge_checks k
                    WHERE k.a = ?2 AND k.b = ?3 AND k.verdict = 'supersede' AND k.resolution IS NULL)),
                status = CASE WHEN EXISTS (SELECT 1 FROM knowledge_checks k WHERE k.a = ?2 AND k.state = 'open' AND k.stage = 3)
                    THEN 'disputed' ELSE status END
              WHERE id = ?1",
            params![id, cref, s.supersedes],
        )
        .map_err(db_err)?;
        let open: bool = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM knowledge_checks WHERE a = ?1 AND state = 'open')",
                [&cref],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        Ok(!open)
    })
    .await
}

/// 충돌이 없는 업무 소식을 사람 확인 없이 저장한다. 저장한 수.
pub async fn save_ready(rc: &ReviewCtx<'_>, tbox: &TBox, max: i64) -> AppResult<usize> {
    let Some(kg) = rc.kg else {
        return Ok(0);
    };
    let mut saved: Vec<Candidate> = Vec::new();
    for c in ready(rc.app, max).await? {
        if saved.iter().any(|s| may_collide(tbox, s, &c)) || !rescreen(rc.app, kg, tbox, &c).await?
        {
            continue;
        }
        let c = get_candidate(rc.app, &c.id).await?;
        match confirm(rc, &c, false, "auto").await {
            Ok(_) => saved.push(c),
            Err(e) => tracing::warn!(candidate = c.id, error = %e, "saving knowledge failed"),
        }
    }
    Ok(saved.len())
}

/// 견주던 지식이 사라진 충돌은 묻지 않고 닫아, 후보가 다시 저장 차례에 들게 한다.
/// 이미 버린 후보의 충돌도 묻지 않고 닫는다.
pub async fn close_orphan_conflicts(app: &Store, kg: &Indexes) -> AppResult<usize> {
    let rows: Vec<(String, String, String)> = app
        .read(|c| {
            let mut st = c
                .prepare_cached(
                    "SELECT id, a, b FROM knowledge_checks WHERE state = 'open' AND stage = 3",
                )
                .map_err(db_err)?;
            let rows = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(db_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
        })
        .await?;
    let mut n = 0;
    for (chk, a, b) in rows {
        if let Some(id) = a.strip_prefix("cand:")
            && is_dropped(app, id).await?
        {
            resolve_unrelated(app, &chk, "버린 후보").await?;
            n += 1;
            continue;
        }
        if nodes::get(&kg.graph, &b)?.is_some() {
            continue;
        }
        resolve_unrelated(app, &chk, "대상 노드 없음").await?;
        if let Some(id) = a.strip_prefix("cand:") {
            exec(
                app,
                "UPDATE knowledge_candidates SET status = 'candidate' WHERE id = ?1 AND status = 'disputed'".into(),
                vec![json!(id)],
            )
            .await?;
        }
        n += 1;
    }
    Ok(n)
}

/// 충돌의 한쪽: 새로 들어온 후보(`cand:`) 또는 이미 저장된 지식.
fn conflict_side(
    key: &str,
    cand: Option<&Candidate>,
    kg: Option<&Indexes>,
) -> AppResult<Option<Value>> {
    if let Some(c) = cand {
        let source = c.sources.as_array().and_then(|a| {
            a.iter()
                .find_map(|s| s.get("resource").and_then(Value::as_str))
        });
        return Ok(Some(json!({
            "ref": key, "title": c.title, "value": c.value, "source": source,
            "at": c.phenomenon_at.unwrap_or(c.created_at),
        })));
    }
    let Some(n) = kg
        .map(|kg| nodes::get(&kg.graph, key))
        .transpose()?
        .flatten()
    else {
        return Ok(None);
    };
    let fm = &n.frontmatter;
    let value = fm.get("value").map(|v| {
        v.as_str()
            .map(str::to_string)
            .unwrap_or_else(|| v.to_string())
    });
    Ok(Some(json!({
        "ref": key, "title": n.title, "value": value,
        "source": fm.pointer("/sources/0/resource").and_then(Value::as_str),
        "at": n.ts(),
    })))
}

/// Today 의 「확인할 지식」: 사람 판정이 필요한 충돌. `candidates` 는 아직 저장 차례를 기다리는 후보다.
pub async fn pending(app: &Store, kg: Option<&Indexes>) -> AppResult<Value> {
    type CheckRow = (
        String,
        String,
        String,
        String,
        Option<String>,
        Option<f64>,
        Ms,
    );
    let (cands, checks, sides): (Vec<Candidate>, Vec<CheckRow>, Vec<Candidate>) = app
        .read(move |c| {
            let cands = candidates_where(
                c,
                &format!("status IN ('candidate', 'disputed') AND (expires_at IS NULL OR expires_at > {NOW_MS})
                   ORDER BY created_at DESC LIMIT {PENDING_MAX}"),
                [],
            )?;
            // 버린 후보의 충돌은 묻지 않는다
            let mut st = c
                .prepare_cached(&format!(
                    "SELECT id, a, b, verdict, reason, confidence, created_at FROM knowledge_checks k
                      WHERE state = 'open' AND stage = 3
                        AND NOT (a LIKE 'cand:%' AND EXISTS (SELECT 1 FROM knowledge_candidates d
                                 WHERE d.id = substr(k.a, 6) AND d.status IN {DROPPED}))
                      ORDER BY created_at DESC LIMIT {PENDING_MAX}"
                ))
                .map_err(db_err)?;
            let checks = st
                .query_map([], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
                })
                .map_err(db_err)?
                .collect::<Result<Vec<CheckRow>, _>>()
                .map_err(db_err)?;
            let sides = candidates_where(
                c,
                "id IN (SELECT substr(a, 6) FROM knowledge_checks WHERE state = 'open' AND stage = 3 AND a LIKE 'cand:%')",
                [],
            )?;
            Ok((cands, checks, sides))
        })
        .await?;
    let mut conflicts = Vec::new();
    for (id, a, b, verdict, reason, confidence, created_at) in checks {
        let cand = a
            .strip_prefix("cand:")
            .and_then(|i| sides.iter().find(|c| c.id == i));
        if a.starts_with("cand:") && cand.is_none() {
            continue;
        }
        let (Some(sa), Some(sb)) = (conflict_side(&a, cand, kg)?, conflict_side(&b, None, kg)?)
        else {
            continue;
        };
        conflicts.push(json!({
            "id": id, "verdict": verdict, "reason": reason, "confidence": confidence, "created_at": created_at.0,
            "fact_key": cand.and_then(|c| c.fact_key.clone()), "a": sa, "b": sb,
        }));
    }
    Ok(json!({"candidates": cands, "conflicts": conflicts}))
}

/// 저장 차례를 하루 넘게 기다리는 후보 수 (진단). 판정 모델이 답하지 않으면 쌓인다.
pub async fn waiting_candidates(app: &Store) -> AppResult<i64> {
    let before = Ms(Utc::now() - Dur::days(1));
    app.read(move |c| {
        c.query_row(
            "SELECT count(*) FROM knowledge_candidates WHERE status = 'candidate' AND created_at < ?1",
            [before],
            |r| r.get(0),
        )
        .map_err(db_err)
    })
    .await
}

/// 단기 후보 GC — 만료된 short 후보는 아카이브(deprecated). 사람에게 묻는 중인 후보는 두고 기다린다.
pub async fn gc(app: &Store) -> AppResult<usize> {
    exec(
        app,
        format!("UPDATE knowledge_candidates SET status = 'deprecated', decided_at = {NOW_MS}, decided_by = 'auto'
           WHERE tier = 'short' AND status = 'candidate' AND expires_at < {NOW_MS} AND NOT EXISTS ({OPEN_CHECK} AND k.stage = 3)"),
        vec![],
    )
    .await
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
