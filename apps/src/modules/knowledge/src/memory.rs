//! 후보 기억 수명주기 — remember · 업무 소식 가르기 · 3단 충돌 게이트 · 자동 저장 · resolve_conflict.
//!
//! short(14일, 링크당 +7일, 최대 28일) → long(OKF 파일) → pinned(최대 20건 / 2,000자).
//! 충돌이 없는 후보는 사람을 거치지 않고 저장하고, 충돌만 사람에게 묻는다.
//! 같은 대상의 Statement 가 있으면: 같은 말은 근거만 붙이고, 내용이 바뀌면 새 Statement 가 앞의 것을 `supersedes` 로 대체한다.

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

use crate::entity_keys::{self, Names, Target};
use crate::nodes::{self, KgNode};
use crate::ontology::TBox;
use crate::qualifiers::{QualCompat, judge_qualifier_compatibility};
use crate::rewrite;
use crate::topics;

pub(crate) const SHORT_DAYS: i64 = 14;
const LINK_DAYS: i64 = 7;
const MAX_SHORT_DAYS: i64 = 28;
const PIN_MAX: usize = 20;
const PIN_MAX_CHARS: usize = 2000;
const STAGE2_SIMILARITY: f64 = 0.45;
const STAGE2_MAX: usize = 3;
/// 뜻이 이만큼 가까운 확정 진술은 이름 · 키가 달라도 같은 대상일 수 있어 2단 판정에 올린다.
/// 다시 뽑은 지식 270건에서 잰 값: 같은 대상을 다르게 부른 쌍은 0.89~0.97, 0.88 이상인 쌍은 모두 25쌍이었다.
const STAGE2_COSINE: f32 = 0.88;
const STAGE2_NEAR: usize = 12;
const PENDING_MAX: i64 = 100;
/// 사람이 확정하지 않고 저장한 지식의 `verified.by`. `human:` 이 아니라 더 새 사실이 자동으로 대체할 수 있다.
pub const AUTO_VERIFIED_BY: &str = "process:auto-save";
/// 앱이 뽑은 후보(수집 자료 · 보낸 글 · 끝난 Run · 끝낸 할 일). 저장하기 전에 업무 소식인지 가른다.
const COLLECTED: &str =
    "(origin IN ('enrich', 'output', 'task') OR (origin = 'run' AND origin_ref LIKE 'run:%'))";
const MERGES_PER_ROUND: usize = 5;
const OPEN_CHECK: &str = "SELECT 1 FROM knowledge_checks k WHERE k.a = 'cand:' || knowledge_candidates.id AND k.state = 'open'";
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
    /// `[{rel, to}]`. `to` 는 urn · `person:<handle>` · `project:<이름>` · `run:<id>` · `task:<id>`.
    pub relations: Option<Value>,
    /// 이 말이 가리키는 저장된 지식 (urn_id 또는 그래프 키). 있으면 그 지식을 다시 쓴다.
    pub same_as: Option<String>,
    /// 앞의 `source_url` · `source_ref` 말고 더 붙일 근거 `[{resource, title?, quote?}]`.
    pub sources: Option<Vec<Value>>,
    /// 이 말의 임베딩 (모델 키, 벡터). 부르는 쪽이 채우면 뜻이 가까운 확정 진술도 견줄 대상으로 올린다.
    #[serde(skip)]
    pub near: Option<(String, Vec<f32>)>,
}

impl RememberArgs {
    /// 임베딩에 넣는 글. 저장된 개념의 벡터와 같은 모양(`[종류] 제목 | key=… | 본문`)으로 만든다.
    pub fn embed_text(&self) -> String {
        let (title, body) = title_and_body(&self.text);
        crate::index::owl2vec_text(&crate::index::Owl2VecInput {
            typ: self.kind.clone().filter(|k| !k.is_empty()),
            title,
            qualifiers: self.qualifiers.clone().unwrap_or_else(|| json!({})),
            fact_key: self.fact_key.clone(),
            description: Some(body).filter(|b| !b.is_empty()),
            neighbors: Vec::new(),
        })
    }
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

/// 첫 줄은 제목, 나머지는 본문(지금 맞는 것). 한 줄뿐이면 그 줄이 둘 다다.
fn title_and_body(text: &str) -> (String, String) {
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let rest = rest.trim();
    let body = if rest.is_empty() { text.trim() } else { rest };
    (clip(first.trim(), 120), body.to_string())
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
    // 도메인이 엔티티의 다른 이름으로 온 키는 그 엔티티의 정본 이름으로 맞춘다: 같은 대상이 한 키로 모인다
    let fact_key = match (kg, a.fact_key.as_deref()) {
        (Some(kg), Some(f)) => Some(Names::load(kg, tbox)?.canonical(f)),
        (_, f) => f.map(str::to_string),
    };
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
        topics::clean_topic(cfg, a.topic.as_deref())
            .or_else(|| topics::clean_topic(cfg, a.subject.as_deref()))
    };
    let (title, body) = title_and_body(&text);
    let quals = a
        .qualifiers
        .clone()
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    let phen = a
        .phenomenon_at
        .as_deref()
        .and_then(tting_task_manager_vault::okf::parse_time);
    let said = if body == title {
        title.clone()
    } else {
        format!("{title}\n{body}")
    };
    let hash = content_hash(&typ, &said, fact_key.as_deref(), a.value.as_deref());
    let mut sources = Vec::new();
    if a.source_url.is_some() || a.quote.is_some() || a.source_ref.is_some() {
        sources.push(json!({"resource": a.source_url.clone().or(a.source_ref.clone()), "quote": a.quote.as_deref().map(tting_task_manager_scrub::scrub), "ref": a.source_ref}));
    }
    sources.extend(a.sources.iter().flatten().cloned());
    let mut relations = topics::relations(tbox, cfg, a.relations.as_ref());
    let project = topic
        .as_deref()
        .map(|t| json!({"rel": "about", "to": format!("project:{t}")}));
    if let Some(p) = project
        && topics::relations(tbox, cfg, Some(&json!([p]))).first() == Some(&p)
        && !relations.contains(&p)
    {
        relations.push(p);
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
                fact_key: fact_key.as_deref(),
                value: a.value.as_deref(),
                qualifiers: &quals,
                about: Vec::new(),
                same_as: a.same_as.as_deref(),
                near: a.near.as_ref().map(|(m, v)| (m.as_str(), v.as_slice())),
            },
        )?,
        None => Screen::default(),
    };
    let Screen {
        stage1,
        disputed,
        supersedes,
        checks,
    } = screened;
    let status = if disputed { "disputed" } else { "candidate" }.to_string();
    let expires = now + Dur::days(SHORT_DAYS);
    let row = NewCandidate {
        id: id.clone(),
        vault,
        bundle: bundle.into(),
        typ,
        title,
        body,
        topic,
        person,
        fact_key,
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
        relations: Value::Array(relations),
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
    /// 이 진술이 관한 엔티티의 urn (저장 직전, 엔티티에 이어진 뒤에만 안다).
    about: Vec<&'a str>,
    same_as: Option<&'a str>,
    /// (모델 키, 벡터)
    near: Option<(&'a str, &'a [f32])>,
}

/// 1단(자동) 게이트의 결과. `supersedes` 는 이 근거로 다시 쓸 지식, `checks` 의 열린 `pending` 은 2단 판정 모델이 가른다.
#[derive(Default)]
struct Screen {
    stage1: Vec<String>,
    disputed: bool,
    supersedes: Option<String>,
    checks: Vec<Check>,
}

fn verified_by_human(fm: &Value) -> bool {
    fm.pointer("/verified/by")
        .and_then(Value::as_str)
        .is_some_and(|b| b.starts_with("human:"))
}

fn value_of(fm: &Value) -> Option<String> {
    fm.get("value").map(|v| {
        v.as_str()
            .map(str::to_string)
            .unwrap_or_else(|| v.to_string())
    })
}

/// 같은 대상의 확정 지식: `fact_key` 가 같은 것과 모델이 짚은 것(`same_as`). 새것부터.
fn same_target(kg: &Indexes, tbox: &TBox, p: &Probe<'_>) -> AppResult<Vec<(KgNode, bool)>> {
    let mut rows: Vec<(KgNode, bool)> = Vec::new();
    if let Some((fk, (_, attribute))) = p.fact_key.and_then(|f| Some((f, entity_keys::split(f)?))) {
        // 속성이 같은 진술 가운데 같은 엔티티의 것: 옛 키의 도메인이 다른 이름이어도, 도메인이 달라도 그 엔티티에 관한 것이면 닿는다
        let found = kg.graph.read(|c| {
            nodes::query(
                c,
                "kind = 'concept' AND json_extract(attrs, '$.vault') = ?2
                   AND substr(json_extract(attrs, '$.fact_key'), instr(json_extract(attrs, '$.fact_key'), ':') + 1) = ?1",
                [attribute, p.vault],
            )
        })?;
        let names = Names::load(kg, tbox)?;
        let me = Target {
            key: fk,
            about: p.about.clone(),
        };
        rows.extend(
            found
                .into_iter()
                .filter(|n| names.same_target(&me, &target_of_node(n)))
                .map(|n| (n, false)),
        );
    }
    if let Some(s) = p.same_as {
        let is = |n: &KgNode| n.key == s || n.urn_id.as_deref() == Some(s);
        for (n, named) in rows.iter_mut() {
            *named = is(n);
        }
        for n in nodes::exact(&kg.graph, s)? {
            let known = rows.iter().any(|(r, _)| r.key == n.key);
            if is(&n) && !known && n.vault.as_deref() == Some(p.vault) {
                rows.push((n, true));
            }
        }
    }
    rows.retain(|(n, _)| n.status.as_deref() != Some("deprecated"));
    rows.sort_by(|a, b| b.0.ts().cmp(&a.0.ts()).then_with(|| a.0.key.cmp(&b.0.key)));
    Ok(rows)
}

fn screen(kg: &Indexes, tbox: &TBox, p: &Probe<'_>) -> AppResult<Screen> {
    let mut out = Screen::default();
    for (n, named) in same_target(kg, tbox, p)? {
        let key = n.key.clone();
        // 제안 · 목표 · 요청은 정해진 것과 견주지 않는다: 대체하지도 충돌하지도 않고 함께 둔다.
        if !tbox.comparable(p.typ, n.typ.as_deref().unwrap_or_default()) {
            out.stage1.push(format!("unsettled_coexist:{key}"));
            out.checks.push(Check::new(
                p.cref,
                key,
                "scoped_coexist",
                1,
                "resolved",
                "제안 · 목표 · 요청과 정해진 것은 함께 둔다",
            ));
            continue;
        }
        // 모델이 같은 대상이라고 짚은 지식은 환경(env)이 다를 때만 따로 둔다: scope 는 모델이 말마다 다르게 적는다
        let compat = if named {
            let env = |q: &Value| json!({"env": q.get("env")});
            judge_qualifier_compatibility(&env(p.qualifiers), &env(&n.qualifiers))
        } else {
            judge_qualifier_compatibility(p.qualifiers, &n.qualifiers)
        };
        if compat == QualCompat::ScopedCoexist {
            out.stage1.push(format!("scoped_coexist:{key}"));
            out.checks.push(Check::new(
                p.cref,
                key,
                "scoped_coexist",
                1,
                "resolved",
                "Qualifier 범위가 달라 공존",
            ));
            continue;
        }
        // 같은 키의 옛 파일이 여럿이면 가장 새 것 하나만 다시 쓴다
        if out.stage1.iter().any(|s| !s.contains("coexist:")) {
            continue;
        }
        let same_value =
            p.value.is_some() && value_of(&n.frontmatter).as_deref().map(norm) == p.value.map(norm);
        if same_value {
            out.stage1.push(format!("duplicate_of:{key}"));
            out.supersedes = Some(key.clone());
            out.checks.push(Check::new(
                p.cref,
                key,
                "duplicate",
                1,
                "resolved",
                "같은 대상의 같은 값 → 근거만 더함",
            ));
        } else if verified_by_human(&n.frontmatter) {
            out.stage1.push(format!("human_protected:{key}"));
            out.checks.push(Check::new(
                p.cref,
                key,
                "pending",
                2,
                "open",
                "사람이 확정한 지식과 같은 대상",
            ));
        } else {
            out.stage1.push(format!("supersede:{key}"));
            out.supersedes = Some(key.clone());
            out.checks.push(Check::new(
                p.cref,
                key,
                "supersede",
                1,
                "resolved",
                "같은 대상 → 저장할 때 같은 말인지 가려 근거를 붙이거나 대체",
            ));
        }
    }
    // 2단 의심 쌍: 뜻이 가깝거나 제목이 비슷한 같은 vault 의 진술. 뜻이 가까운 것을 먼저 올린다
    if tbox.is_claim(p.typ) {
        let taken: Vec<String> = out.checks.iter().map(|c| c.b.clone()).collect();
        let suspect = |n: &KgNode| {
            n.kind == "concept"
                && n.vault.as_deref() == Some(p.vault)
                && n.status.as_deref() != Some("deprecated")
                && !taken.contains(&n.key)
                && n.typ
                    .as_deref()
                    .is_some_and(|t| tbox.is_claim(t) && tbox.comparable(p.typ, t))
        };
        let mut suspects: Vec<(String, &'static str)> = Vec::new();
        if let Some((model, v)) = p.near
            && kg.manifest().build.embedding_model.as_deref() == Some(model)
        {
            let near: Vec<(String, f32)> = kg
                .vectors
                .nearest(v, STAGE2_NEAR)?
                .into_iter()
                .filter(|(_, s)| *s >= STAGE2_COSINE)
                .collect();
            let keys: Vec<String> = near.iter().map(|(k, _)| k.clone()).collect();
            let found = nodes::get_many(&kg.graph, &keys)?;
            for (key, _) in near {
                if found.iter().any(|n| n.key == key && suspect(n)) {
                    suspects.push((key, "뜻이 가까운 확정 진술"));
                }
            }
        }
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
            .filter(|n| suspect(n))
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
        for (_, key) in sim {
            if !suspects.iter().any(|(k, _)| k == &key) {
                suspects.push((key, "제목이 비슷한 확정 진술"));
            }
        }
        for (key, reason) in suspects.into_iter().take(STAGE2_MAX) {
            out.checks
                .push(Check::new(p.cref, key, "pending", 2, "open", reason));
        }
    }
    Ok(out)
}

fn target_of_node(n: &KgNode) -> Target<'_> {
    Target {
        key: n.fact_key.as_deref().unwrap_or_default(),
        about: entity_keys::about_of(&n.frontmatter),
    }
}

/// 정해진 말이 저장된 대상의 앞선 제안 · 요청을 닫는다: 그것을 지난 것으로 내리고, 정해진 말의 파일이 `supersedes` 로 잇는다.
/// 같은 대상은 `fact_key` 와 엔티티로 본다. 정해진 말과 같은 때이거나 뒤에 나온 제안은 그대로 둔다. 닫은 수를 돌려준다 (닫았으면 kg 를 다시 맞춘다).
pub fn close_answered(kg: &Indexes, tbox: &TBox, vault_root: &Path) -> AppResult<usize> {
    // 같은 대상끼리 묶는다: 같은 vault · 같은 속성이고, 같은 엔티티의 것 (`entity_keys::Names::same_target`)
    let names = Names::load(kg, tbox)?;
    let mut groups: Vec<Vec<KgNode>> = Vec::new();
    for n in nodes::of_kind(&kg.graph, "concept")? {
        if n.is_deprecated() || n.path.is_none() || n.vault.is_none() || n.fact_key.is_none() {
            continue;
        }
        let same = |g: &Vec<KgNode>| {
            g.iter().any(|o| {
                o.vault == n.vault && names.same_target(&target_of_node(o), &target_of_node(&n))
            })
        };
        match groups.iter().position(same) {
            Some(i) => groups[i].push(n),
            None => groups.push(vec![n]),
        }
    }
    let mut closed = 0;
    for group in groups {
        let typ = |n: &KgNode| n.typ.clone().unwrap_or_default();
        let settled: Vec<&KgNode> = group
            .iter()
            .filter(|n| tbox.is_claim(&typ(n)) && !tbox.is_unsettled(&typ(n)))
            .collect();
        // 닫는 것은 적용 범위가 같은 정해진 말 가운데 가장 새 것이다
        let mut answers: std::collections::BTreeMap<String, (&KgNode, Vec<&KgNode>)> =
            std::collections::BTreeMap::new();
        for n in &group {
            let head = settled
                .iter()
                .filter(|h| tbox.answers(&typ(h), &typ(n)) && n.ts() < h.ts())
                .filter(|h| {
                    judge_qualifier_compatibility(&h.qualifiers, &n.qualifiers) == QualCompat::Same
                })
                .max_by_key(|h| (h.ts(), h.key.clone()));
            if let Some(h) = head {
                answers
                    .entry(h.key.clone())
                    .or_insert_with(|| (*h, Vec::new()))
                    .1
                    .push(n);
            }
        }
        for (head, answered) in answers.into_values() {
            let relations: Vec<Value> = answered
                .iter()
                .filter_map(|n| n.urn_id.as_ref())
                .map(|urn| json!({"rel": "supersedes", "to": urn}))
                .collect();
            let head_path = head.path.as_deref().unwrap_or_default();
            if let Err(e) = rewrite::add_evidence(vault_root, head_path, &json!([]), &relations) {
                tracing::warn!(path = %head_path, error = %e, "linking the answered proposal failed");
                continue;
            }
            for n in answered {
                let path = n.path.as_deref().unwrap_or_default();
                match tting_task_manager_vault::write::deprecate(vault_root, path) {
                    Ok(()) => closed += 1,
                    Err(e) => {
                        tracing::warn!(path = %path, error = %e, "closing the answered proposal failed")
                    }
                }
            }
        }
    }
    Ok(closed)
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
        let human = verified_by_human(ofm);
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
            // 대체도 되풀이도 새 문서를 만들지 않는다: 저장할 때 그 지식을 다시 쓰거나 근거만 더한다
            "supersede" | "duplicate" if state == "resolved" => {
                exec(
                    app,
                    "UPDATE knowledge_candidates SET supersedes = coalesce(supersedes, ?2) WHERE id = ?1".into(),
                    vec![json!(cid), json!(b)],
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

/// 후보의 관계를 머리말에 쓰는 꼴로 바꾼다. 가리키는 프로젝트 문서가 없으면 만든다.
fn written_relations(rc: &ReviewCtx<'_>, c: &Candidate) -> AppResult<Vec<Value>> {
    let mut out = Vec::new();
    for r in c.relations.as_array().into_iter().flatten() {
        let (Some(rel), Some(to)) = (
            r.get("rel").and_then(Value::as_str),
            r.get("to").and_then(Value::as_str),
        ) else {
            continue;
        };
        // 아직 엔티티로 가르지 않은 대상은 저장한 뒤에 엔티티 층이 잇는다
        if topics::is_pending(to) {
            continue;
        }
        if let Some(name) = to.strip_prefix("project:") {
            topics::ensure_project(rc.vault_root, &c.vault, name)?;
        }
        out.push(json!({"rel": rel, "to": topics::urn_of(to)}));
    }
    Ok(out)
}

/// 확정 OKF 머리말.
fn build_frontmatter(
    c: &Candidate,
    slug: &str,
    pinned: bool,
    verified_by: &str,
    now_iso: &str,
    relations: &[Value],
    change: Option<&Replaces>,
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
    let sources = rewrite::entries(&c.sources);
    if !sources.is_empty() {
        m.insert(ys("sources"), yv(&Value::Array(sources)));
    }
    if let Some(r) = change {
        // 이 Statement 가 앞의 것을 대체한 까닭. 이력은 쌓지 않는다: `supersedes` 계보가 이력이다
        let mut ch = Mapping::new();
        ch.insert(ys("what"), ys(&clip_line(&r.what, 200)));
        if let Some(why) = r.why.as_deref().filter(|w| !w.trim().is_empty()) {
            ch.insert(ys("why"), ys(&clip_line(why, 200)));
        }
        m.insert(ys("change"), serde_yaml::Value::Mapping(ch));
    }
    if !relations.is_empty() {
        m.insert(ys("relations"), yv(&Value::Array(relations.to_vec())));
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
    /// 있는 지식을 다시 쓸 때 묻는 모델과 지침. 사람이 고른 저장은 묻지 않는다.
    pub rewriter: Option<Rewriter<'a>>,
}

/// 다시 쓰기에 쓰는 모델과 두 지침: 근거가 하는 일을 가르는 것(`system`), 앱 언어로 옮겨 쓰는 것(`retell`).
pub struct Rewriter<'a> {
    pub judge: &'a Judge,
    pub system: &'a str,
    pub retell: &'a str,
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

/// 새 Statement 가 앞의 것을 대체할 때 적는 글.
struct Replaces {
    /// 지금 맞는 것 (새 Statement 의 본문).
    now: String,
    /// 무엇이 어떻게 바뀌었나 · 왜.
    what: String,
    why: Option<String>,
    title: Option<String>,
}

/// 같은 대상의 Statement 가 있을 때 후보가 가는 길.
enum Merged {
    /// 같은 말이라 그 Statement 에 근거만 붙였다.
    Saved(ReviewResult),
    /// 사람의 답이나 모델을 기다린다. 이번에는 저장하지 않는다.
    Waits,
    /// 다른 대상이었다. 따로 새 지식으로 쓴다.
    Apart,
    /// 내용이 바뀌었다. 새 Statement 를 쓰고 앞의 것을 `supersedes` 로 대체한다.
    Replace(Replaces),
}

/// 후보가 가리키는, 아직 살아 있는 Statement.
fn target_of(rc: &ReviewCtx<'_>, c: &Candidate) -> AppResult<Option<KgNode>> {
    let (Some(key), Some(kg)) = (&c.supersedes, rc.kg) else {
        return Ok(None);
    };
    Ok(nodes::get(&kg.graph, key)?.filter(|n| n.path.is_some() && !n.is_deprecated()))
}

async fn check_verdict(app: &Store, cref: &str, key: &str) -> AppResult<Option<String>> {
    let (a, b) = (cref.to_string(), key.to_string());
    app.read(move |c| {
        c.query_row(
            "SELECT verdict FROM knowledge_checks WHERE a = ?1 AND b = ?2",
            [&a, &b],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_err)
    })
    .await
}

/// 이 쌍을 사람에게 묻는다. 사람이 이미 답한 쌍은 다시 열지 않는다.
async fn ask_person(
    rc: &ReviewCtx<'_>,
    c: &Candidate,
    key: &str,
    verdict: &'static str,
    reason: &str,
) -> AppResult<()> {
    let cref = format!("cand:{}", c.id);
    exec(
        rc.app,
        "INSERT INTO knowledge_checks (id, a, b, verdict, stage, state, reason) VALUES (?1, ?2, ?3, ?4, 3, 'open', ?5)
         ON CONFLICT (a, b) DO UPDATE SET verdict = excluded.verdict, stage = 3, state = 'open', reason = excluded.reason, resolved_at = NULL
          WHERE knowledge_checks.resolution IS NULL".into(),
        vec![json!(format!("chk_{}", new_id())), json!(cref), json!(key), json!(verdict), json!(reason)],
    )
    .await?;
    if verdict == "contradict" {
        exec(
            rc.app,
            "UPDATE knowledge_candidates SET status = 'disputed' WHERE id = ?1 AND status = 'candidate'".into(),
            vec![json!(c.id)],
        )
        .await?;
        record_truth(
            rc.app,
            rc.runtime_dir,
            &cref,
            "disputed",
            "judge",
            Some(reason),
            Some(key),
        )
        .await?;
    }
    Ok(())
}

/// 모델에게 묻는다: 새 근거가 저장된 Statement 와 같은 말인가(`Ok(None)`), 내용을 바꾸는가(`Ok(Some)`), 모순 · 다른 대상인가(`Err`).
async fn judged_change(
    rc: &ReviewCtx<'_>,
    c: &Candidate,
    n: &KgNode,
    now_text: &str,
) -> AppResult<Option<Result<Option<Replaces>, &'static str>>> {
    let Some(Rewriter {
        judge,
        system,
        retell,
    }) = &rc.rewriter
    else {
        return Ok(None);
    };
    let language = if judge.language.is_empty() {
        String::new()
    } else {
        tting_task_manager_i18n::language_label(&judge.language)
    };
    let input = json!({
        "current": {"title": n.title, "now": clip(now_text, 1500), "fact_key": n.fact_key, "value": value_of(&n.frontmatter), "at": n.ts()},
        "evidence": {"title": c.title, "text": clip(&c.body, 1500), "quote": c.quote.as_deref().map(|q| clip(q, 600)), "value": c.value, "at": c.phenomenon_at.unwrap_or(c.created_at)},
        "write_in": language,
    });
    let out = judge
        .judge(
            system,
            &tting_task_manager_scrub::scrub(&input.to_string()),
            &crate::schema::rewrite(&language),
        )
        .await?;
    let out = retold(judge, retell, out).await;
    let s = |k: &str| {
        out.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
    };
    let effect = s("effect").unwrap_or("unrelated");
    Ok(Some(match (effect, s("now"), s("what")) {
        ("same", ..) => Ok(None),
        ("extends" | "overturns", Some(now), Some(what)) => Ok(Some(Replaces {
            now: now.to_string(),
            what: what.to_string(),
            why: s("why").map(str::to_string),
            title: s("title").map(str::to_string),
        })),
        ("contradicts", ..) => Err("contradict"),
        _ => Err("unrelated"),
    }))
}

/// 다시 쓴 글(`now` · `what` · `why`)이 원문 언어로 나왔으면 앱 언어로 한 번 옮겨 쓰게 한다. 그래도 아니면 그대로 쓴다.
async fn retold(judge: &Judge, system: &str, mut out: Value) -> Value {
    use tting_task_manager_model::retell;
    let keys: Vec<&str> = ["now", "what", "why", "title"]
        .into_iter()
        .filter(|k| {
            out.get(*k)
                .and_then(Value::as_str)
                .is_some_and(|t| !t.trim().is_empty())
        })
        .collect();
    let texts: Vec<String> = keys
        .iter()
        .map(|k| out[*k].as_str().unwrap_or_default().to_string())
        .collect();
    let said: Vec<&str> = texts.iter().map(String::as_str).collect();
    if !retell::needed(&judge.language, &said) {
        return out;
    }
    match judge
        .judge(
            system,
            &retell::request(&judge.language, &texts),
            &retell::SCHEMA,
        )
        .await
    {
        Ok(v) => {
            for (k, t) in keys.iter().zip(retell::replies(&v, texts.len())) {
                if let Some(t) = t {
                    out[*k] = json!(t);
                }
            }
        }
        Err(e) => tracing::debug!(error = %e, "retelling the rewrite skipped"),
    }
    out
}

/// 같은 말이면 그 Statement 에 근거만 붙이고 끝낸다. 내용이 바뀌면 대체할 글을 돌려준다.
async fn merge(rc: &ReviewCtx<'_>, c: &Candidate, n: &KgNode, by: &str) -> AppResult<Merged> {
    let path = n.path.clone().unwrap_or_default();
    let cref = format!("cand:{}", c.id);
    let verdict = check_verdict(rc.app, &cref, &n.key).await?;
    let same = if verdict.as_deref() == Some("duplicate") {
        true
    } else if by == "human" {
        false
    } else {
        let now_text = std::fs::read_to_string(rc.vault_root.join(&path))
            .map(|t| tting_task_manager_vault::fm::split(&t).1.trim().to_string())
            .unwrap_or_default();
        match judged_change(rc, c, n, &now_text).await? {
            None => return Ok(Merged::Waits),
            Some(Ok(None)) => true,
            Some(Ok(Some(_))) if verified_by_human(&n.frontmatter) => {
                ask_person(
                    rc,
                    c,
                    &n.key,
                    "supersede",
                    "사람이 확정한 지식을 바꾸는 새 근거",
                )
                .await?;
                return Ok(Merged::Waits);
            }
            Some(Ok(Some(r))) => return Ok(Merged::Replace(r)),
            Some(Err("contradict")) => {
                ask_person(rc, c, &n.key, "contradict", "같은 대상에 대해 어긋나는 말").await?;
                return Ok(Merged::Waits);
            }
            Some(Err(_)) => {
                // 다른 대상이다: 같은 키로 다시 걸리지 않게 키를 떼고 새 지식으로 쓴다
                exec(
                    rc.app,
                    "UPDATE knowledge_candidates SET supersedes = NULL,
                        value = CASE WHEN fact_key = ?2 THEN NULL ELSE value END,
                        fact_key = CASE WHEN fact_key = ?2 THEN NULL ELSE fact_key END WHERE id = ?1".into(),
                    vec![json!(c.id), json!(n.fact_key)],
                )
                .await?;
                exec(
                    rc.app,
                    format!("UPDATE knowledge_checks SET verdict = 'unrelated', state = 'resolved', resolved_at = {NOW_MS} WHERE a = ?1 AND b = ?2 AND resolution IS NULL"),
                    vec![json!(cref), json!(n.key)],
                )
                .await?;
                return Ok(Merged::Apart);
            }
        }
    };
    if !same {
        // 사람이 충돌에서 새 말을 골랐다: 그 말이 그대로 새 Statement 가 된다
        return Ok(Merged::Replace(Replaces {
            now: c.body.clone(),
            what: clip_line(&c.body, 200),
            why: None,
            title: Some(c.title.clone()),
        }));
    }
    let relations = written_relations(rc, c)?;
    rewrite::add_evidence(rc.vault_root, &path, &c.sources, &relations)?;
    let rel = path
        .strip_prefix(&format!("{}/", c.vault))
        .unwrap_or(&path)
        .to_string();
    exec(
        rc.app,
        format!("UPDATE knowledge_candidates SET status = 'confirmed', tier = 'long', file_path = ?2, urn_id = ?3,
           decided_at = {NOW_MS}, decided_by = ?4, expires_at = NULL WHERE id = ?1"),
        vec![json!(c.id), json!(rel), json!(n.urn_id), json!(by)],
    )
    .await?;
    record_truth(
        rc.app,
        rc.runtime_dir,
        &cref,
        "confirmed",
        by,
        Some("같은 말: 저장된 지식에 근거를 더함"),
        n.urn_id.as_deref(),
    )
    .await?;
    Ok(Merged::Saved(ReviewResult {
        id: c.id.clone(),
        status: "confirmed".into(),
        file_path: Some(path),
        urn_id: n.urn_id.clone(),
    }))
}

/// 새 Statement 가 `n` 을 대체할 때의 후보: 키 · 범위는 앞의 것을 잇고, 본문은 지금 맞는 것으로 둔다.
fn replacing(c: &Candidate, n: &KgNode, r: &Replaces) -> Candidate {
    let mut c = c.clone();
    c.body = r.now.clone();
    c.title = r
        .title
        .clone()
        .or_else(|| n.title.clone())
        .unwrap_or(c.title);
    c.fact_key = c.fact_key.or_else(|| n.fact_key.clone());
    if !c.qualifiers.as_object().is_some_and(|o| !o.is_empty()) {
        c.qualifiers = n.qualifiers.clone();
    }
    c
}

/// 후보를 vault 의 OKF 파일로 확정한다. 같은 대상의 Statement 가 있으면: 같은 말은 근거만 붙이고,
/// 내용이 바뀌면 새 Statement 를 쓰고 앞의 것을 `deprecated` 로 내려 `supersedes` 로 잇는다(앞 파일의 본문 · 근거는 그대로 둔다).
/// `by` 는 `human` 또는 `auto`.
async fn confirm(
    rc: &ReviewCtx<'_>,
    c: &Candidate,
    pin: bool,
    by: &str,
) -> AppResult<ReviewResult> {
    let id = c.id.as_str();
    let mut fresh = None;
    let mut replaced: Option<(KgNode, Replaces)> = None;
    if let Some(n) = target_of(rc, c)? {
        match merge(rc, c, &n, by).await? {
            Merged::Saved(r) => return Ok(r),
            Merged::Waits => {
                return Ok(ReviewResult {
                    id: id.into(),
                    status: "candidate".into(),
                    file_path: None,
                    urn_id: None,
                });
            }
            Merged::Apart => fresh = Some(get_candidate(rc.app, id).await?),
            Merged::Replace(r) => {
                fresh = Some(replacing(c, &n, &r));
                replaced = Some((n, r));
            }
        }
    }
    let c = fresh.as_ref().unwrap_or(c);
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
    let mut relations = written_relations(rc, c)?;
    let old = replaced.as_ref().map(|(n, _)| n);
    // 앞의 Statement 와 같은 폴더에 둔다: 계보가 한 주제에 모인다
    let beside = old
        .and_then(|n| n.path.as_deref())
        .and_then(|p| p.splitn(3, '/').nth(2))
        .and_then(|inner| inner.rsplit_once('/'))
        .map(|(dir, file)| (dir.to_string(), file.to_string()));
    if let Some(n) = old {
        let to = n
            .urn_id
            .clone()
            .or_else(|| beside.as_ref().map(|(_, file)| format!("./{file}")));
        if let Some(to) = to {
            relations.push(json!({"rel": "supersedes", "to": to}));
        }
    }
    let fm = build_frontmatter(
        c,
        &slug,
        pin,
        &rc.verified_by,
        &rc.now_iso,
        &relations,
        replaced.as_ref().map(|(_, r)| r),
    );
    let dir = match (&beside, c.bundle.as_str()) {
        // 티켓 번호로 된 옛 폴더는 잇지 않는다: 새 진술은 제 주제 폴더로 간다
        (Some((dir, _)), _) if !tting_task_manager_vault::okf::looks_like_ticket(dir) => {
            dir.clone()
        }
        (None, "user") => c.person.clone().unwrap_or_else(|| "me".into()),
        _ => topics::folder(c.topic.as_deref()),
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
    if let Some(p) = old.and_then(|n| n.path.as_deref())
        && let Err(e) = tting_task_manager_vault::write::deprecate(rc.vault_root, p)
    {
        tracing::warn!(path = %p, error = %e, "mark superseded statement deprecated failed");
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
    if let Some(n) = old {
        record_truth(
            rc.app,
            rc.runtime_dir,
            &n.key,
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
                exec(
                    app,
                    "UPDATE knowledge_candidates SET supersedes = NULL WHERE id = ?1 AND supersedes = ?2".into(),
                    vec![json!(c), json!(b)],
                )
                .await?;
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
                &format!("status = 'candidate' AND relevance IS NULL AND {COLLECTED} ORDER BY created_at LIMIT ?1"),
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
            let from = match c.origin.as_str() {
                "enrich" => "collected",
                "output" => "sent",
                work => work,
            };
            json!({"i": i, "from": from, "topic": c.topic, "type": c.typ, "title": c.title, "body": clip(&c.body, RELEVANCE_CLIP),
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
                   WHERE id = ?1 AND status = 'candidate' AND relevance IS NULL"),
                vec![json!(c.id), json!(rel)],
            )
            .await?;
            if dropped > 0 {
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
pub(crate) async fn ready(app: &Store, max: i64) -> AppResult<Vec<Candidate>> {
    app.read(move |c| {
        candidates_where(
            c,
            &format!("status = 'candidate' AND (relevance = 'work' OR NOT {COLLECTED}) AND NOT EXISTS ({OPEN_CHECK})
               AND {} ORDER BY created_at, rowid LIMIT ?1", crate::work::released()),
            [max],
        )
    })
    .await
}

/// 같은 회차에 저장한 `a` 와 `b` 가 서로 충돌할 수 있는가. 그렇다면 `b` 는 `a` 가 kg 에 들어간 다음 회차에 견준다.
fn may_collide(tbox: &TBox, a: &Candidate, b: &Candidate) -> bool {
    a.vault == b.vault
        && tbox.comparable(&a.typ, &b.typ)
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
            about: entity_keys::about_of(&json!({"relations": c.relations})),
            same_as: None,
            near: None,
        },
    )?;
    let id = c.id.clone();
    app.write(move |tx| {
        for k in &s.checks {
            insert_check(tx, k)?;
        }
        // 사람이 이미 답한 쌍은 `insert_check` 가 건드리지 않는다. 그 답을 뒤집지 않게 판정 표에 남은 것만 따른다.
        tx.execute(
            "UPDATE knowledge_candidates SET
                supersedes = coalesce(supersedes, (SELECT k.b FROM knowledge_checks k
                    WHERE k.a = ?2 AND k.b = ?3 AND k.verdict IN ('supersede', 'duplicate') AND k.resolution IS NULL)),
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
    let mut merges = 0;
    for c in ready(rc.app, max).await? {
        if saved.iter().any(|s| may_collide(tbox, s, &c)) || !rescreen(rc.app, kg, tbox, &c).await?
        {
            continue;
        }
        let c = get_candidate(rc.app, &c.id).await?;
        // 다시 쓰기는 모델을 한 번씩 부른다: 한 회차에 몇 건만 한다
        if c.supersedes.is_some() {
            if merges >= MERGES_PER_ROUND {
                continue;
            }
            merges += 1;
        }
        match confirm(rc, &c, false, "auto").await {
            Ok(r) if r.status == "confirmed" => saved.push(c),
            Ok(_) => {}
            Err(e) => tracing::warn!(candidate = c.id, error = %e, "saving knowledge failed"),
        }
    }
    Ok(saved.len())
}

/// 견주던 지식이 사라진 충돌은 묻지 않고 닫아, 후보가 다시 저장 차례에 들게 한다.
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
            let mut st = c
                .prepare_cached(&format!(
                    "SELECT id, a, b, verdict, reason, confidence, created_at FROM knowledge_checks
                      WHERE state = 'open' AND stage = 3 ORDER BY created_at DESC LIMIT {PENDING_MAX}"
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

/// 저장 차례를 하루 넘게 기다리는 후보 수 (진단). 판정 모델이 답하지 않으면 쌓인다. 받아들이기를 기다리는 Run 의 후보는 세지 않는다.
pub async fn waiting_candidates(app: &Store) -> AppResult<i64> {
    let before = Ms(Utc::now() - Dur::days(1));
    app.read(move |c| {
        c.query_row(
            &format!(
                "SELECT count(*) FROM knowledge_candidates WHERE status = 'candidate' AND created_at < ?1 AND {}",
                crate::work::released()
            ),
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
