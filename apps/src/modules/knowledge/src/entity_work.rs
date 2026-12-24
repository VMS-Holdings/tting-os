//! 엔티티 층이 도는 자리: 저장한 지식 잇기(저장할 때마다) · 이미 있던 지식 잇기(켰을 때만) · 비슷한 엔티티 합치기(하루 한 번).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tting_task_manager_base::hash::urn_id;
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::EmbeddingSettings;
use tting_task_manager_db::db_err;
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_index::Indexes;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_store::people;

use crate::entities::{self, Dictionary, Entity, MENTIONS, PENDING, Shown};
use crate::entity_link::{KnownFor, LinkReport, Linker, Mention, Near, Statement, is_linked};
use crate::facts::APP;
use crate::memory::{Candidate, Judge};
use crate::nodes::{self, KgNode};
use crate::ontology::TBox;
use crate::{embed, queries, rewrite, schema, service};

const RESOLVE_SKILL: &str = "knowledge/entity-resolve";
const LINK_SKILL: &str = "knowledge/entity-link";
const MENTIONS_SKILL: &str = "knowledge/entity-mentions";
/// 후보의 관계 JSON 에서 아직 가르지 않은 대상을 찾는 글자.
const PENDING_MARK: &str = "\"to\":\"?";
const NEAR_TOP: usize = 3;
/// 이름끼리의 코사인이 이보다 낮으면 후보로도 올리지 않는다. 같은 것인지는 모델이 가른다: 이 값은 후보를 추리기만 한다.
const NEAR_MIN: f64 = 0.6;
/// 이미 있는 엔티티끼리 견줄 때의 문턱. 쌍마다 판정 모델에 물으므로 더 가까운 것만 올린다.
const MERGE_NEAR_MIN: f64 = 0.74;
const NEAR_BATCH: usize = 64;
const NEAR_TIMEOUT: Duration = Duration::from_secs(20);
const SHOWN: usize = 60;
const TEXT_CLIP: usize = 600;
const KNOWLEDGE_SHOWN: usize = 6;
const TITLE_CLIP: usize = 120;
const TRIED_FILE: &str = "entity-linked.json";

fn system(ctx: &Ctx, skill: &str) -> AppResult<String> {
    ctx.skills.get().render(
        skill,
        "system",
        &tting_task_manager_skills::slots! {"language" => ctx.lang_label()},
    )
}

/// 글 하나에 보여 줄 사전 `[{type, name, aliases}]`. 글에 이름이 나온 엔티티가 먼저 온다.
pub async fn shown_for(ctx: &Ctx, text: &str) -> AppResult<Vec<Value>> {
    let dict = dictionary(ctx, &service::tbox(ctx)?).await;
    Ok(dict.shown(&[text], SHOWN).named())
}

/// 엔티티를 가르고 잇는 물음은 짧고 많다: 판정 모델 대신 묶음 처리용 모델(`models.batch`)로 묻는다.
fn batch(ctx: &Ctx, judge: &Judge) -> Judge {
    Judge {
        model: ctx.config().models.batch,
        ..judge.clone()
    }
}

fn vaults(ctx: &Ctx) -> Vec<String> {
    ctx.config().vaults.keys().cloned().collect()
}

type PersonRow = (String, Option<String>, String, String);

/// 설정의 사람 · 프로젝트, 이 앱 자신, 수집 자료의 사람. 파일이 없어도 사전에 들어, 지식이 가리킬 때 파일이 생긴다.
pub(crate) async fn configured(ctx: &Ctx) -> Vec<Entity> {
    let cfg = ctx.config();
    let Some(vault) = cfg.default_vault().map(str::to_string) else {
        return Vec::new();
    };
    let person =
        |urn: String, title: String, aliases: Vec<String>, home: Option<(String, String)>| Entity {
            urn,
            typ: "person".into(),
            title,
            aliases,
            description: None,
            vault: vault.clone(),
            path: None,
            home,
            part_of: Vec::new(),
            distinct_from: Vec::new(),
        };
    let mut out: Vec<Entity> = cfg
        .people
        .iter()
        .map(|p| {
            let dir = tting_task_manager_vault::write::slugify(&p.handle);
            person(
                urn_id("person", &p.handle),
                p.name.clone().unwrap_or_else(|| p.handle.clone()),
                vec![p.handle.clone()],
                Some((format!("user/{dir}/profile.md"), format!("person-{dir}"))),
            )
        })
        .collect();
    for name in crate::topics::project_names(&cfg) {
        let slug = tting_task_manager_vault::write::slugify(&name);
        let mut p = person(
            urn_id("project", &name),
            name,
            Vec::new(),
            Some((
                format!("knowledge/{slug}/project-{slug}.md"),
                format!("project-{slug}"),
            )),
        );
        p.typ = "project".into();
        out.push(p);
    }
    // 이 앱 자신: 다른 이름으로 적힌 지식도 한 엔티티로 모이게 처음부터 사전에 둔다
    let mut app = person(
        urn_id("system", &entities::norm(APP)),
        APP.into(),
        Vec::new(),
        Some((
            format!("knowledge/{}/system-{APP}.md", entities::FOLDER),
            format!("system-{APP}"),
        )),
    );
    app.typ = "system".into();
    out.push(app);
    let Ok(mem) = ctx.memory_sqlite() else {
        return out;
    };
    let rows = mem
        .read(|c| {
            let mut st = c
                .prepare_cached(
                    "SELECT i.id, i.title, i.source, i.source_id FROM items i
                      WHERE i.kind = 'person' AND i.invalid_at IS NULL ORDER BY i.id",
                )
                .map_err(db_err)?;
            let people: Vec<PersonRow> = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .map_err(db_err)?
                .collect::<Result<_, _>>()
                .map_err(db_err)?;
            let mut st = c
                .prepare_cached(
                    "SELECT person_id, handle, display_name FROM identities ORDER BY id",
                )
                .map_err(db_err)?;
            let names: Vec<(String, Option<String>, Option<String>)> = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(db_err)?
                .collect::<Result<_, _>>()
                .map_err(db_err)?;
            Ok((people, names))
        })
        .await;
    let Ok((rows, names)) = rows else {
        return out;
    };
    for (id, title, source, source_id) in rows {
        let roster = source == "roster";
        let urn = if roster {
            urn_id("person", &source_id)
        } else {
            urn_id("person", &format!("memory:{id}"))
        };
        let aliases: Vec<String> = names
            .iter()
            .filter(|(p, _, _)| p == &id)
            .flat_map(|(_, h, d)| [h.clone(), d.clone()])
            .flatten()
            .filter_map(|n| entities::clean_name(&n))
            .collect();
        let Some(title) = title.as_deref().and_then(entities::clean_name) else {
            continue;
        };
        out.push(person(urn, title, aliases, None));
    }
    out
}

/// 지금 사전: vault 의 엔티티 파일과, 설정 · 수집 자료가 아는 사람 · 프로젝트.
pub async fn dictionary(ctx: &Ctx, tbox: &TBox) -> Dictionary {
    let d = Dictionary::load(&ctx.paths.vault_root(), &vaults(ctx), tbox);
    d.with_people(configured(ctx).await)
}

/// 이름끼리 임베딩을 견줘 뜻이 가까운 엔티티를 찾는다. 같은 회차에 막 생긴 엔티티도 견줄 수 있게 색인을 거치지 않는다.
struct NameNear {
    /// 이름끼리의 코사인이 이보다 낮으면 가깝다고 보지 않는다
    min: f64,
    cfg: EmbeddingSettings,
    models: PathBuf,
    vectors: tokio::sync::Mutex<HashMap<String, Vec<f32>>>,
}

#[async_trait]
impl Near for NameNear {
    async fn near(&self, name: &str, others: &[(String, Vec<String>)]) -> Vec<String> {
        let mut vectors = self.vectors.lock().await;
        let mut missing: Vec<String> = std::iter::once(name)
            .chain(
                others
                    .iter()
                    .flat_map(|(_, names)| names.iter().map(String::as_str)),
            )
            .filter(|n| !vectors.contains_key(*n))
            .map(str::to_string)
            .collect();
        missing.sort();
        missing.dedup();
        for chunk in missing.chunks(NEAR_BATCH) {
            match embed::try_embed_texts(&self.cfg, &self.models, chunk, NEAR_TIMEOUT).await {
                Some((_, vecs)) => vectors.extend(chunk.iter().cloned().zip(vecs)),
                None => return Vec::new(),
            }
        }
        let Some(mine) = vectors.get(name) else {
            return Vec::new();
        };
        let mut hits: Vec<(f64, &String)> = others
            .iter()
            .filter_map(|(urn, names)| {
                let best = names
                    .iter()
                    .filter_map(|n| vectors.get(n))
                    .map(|v| embed::cosine(mine, v))
                    .fold(f64::MIN, f64::max);
                (best >= self.min).then_some((best, urn))
            })
            .collect();
        hits.sort_by(|a, b| b.0.total_cmp(&a.0));
        hits.into_iter()
            .take(NEAR_TOP)
            .map(|(_, u)| u.clone())
            .collect()
    }
}

fn near(ctx: &Ctx, min: f64) -> Option<NameNear> {
    let cfg = ctx.config().embeddings;
    let router = cfg.router_url.as_deref().is_some_and(|u| !u.is_empty());
    (cfg.local || router).then(|| NameNear {
        cfg,
        models: ctx.paths.embed_models_dir(),
        min,
        vectors: Default::default(),
    })
}

struct Systems {
    resolve: String,
    link: String,
}

impl Systems {
    fn load(ctx: &Ctx) -> AppResult<Self> {
        Ok(Self {
            resolve: system(ctx, RESOLVE_SKILL)?,
            link: system(ctx, LINK_SKILL)?,
        })
    }
}

/// 지식 묶음을 지금 사전에 대고 엔티티에 잇는다. 돌려주는 것은 지식마다 머리말에 더할 관계다.
pub async fn link_statements(
    ctx: &Ctx,
    judge: &Judge,
    dict: &mut Dictionary,
    sts: &[Statement],
) -> AppResult<(Vec<Vec<Value>>, LinkReport)> {
    let judge = &batch(ctx, judge);
    let tbox = service::tbox(ctx)?;
    let sys = Systems::load(ctx)?;
    let root = ctx.paths.vault_root();
    let all_vaults = vaults(ctx);
    let near = near(ctx, NEAR_MIN);
    let linker = Linker {
        vault_root: &root,
        tbox: &tbox,
        judge,
        vaults: &all_vaults,
        resolve_system: &sys.resolve,
        link_system: &sys.link,
        near: near.as_ref().map(|n| n as &dyn Near),
    };
    linker.run(dict, sts).await
}

fn pending_of(c: &Candidate) -> (Vec<Mention>, Vec<(String, String)>) {
    let mut mentions = Vec::new();
    let mut people = Vec::new();
    for r in c.relations.as_array().into_iter().flatten() {
        let (Some(rel), Some(to)) = (r["rel"].as_str(), r["to"].as_str()) else {
            continue;
        };
        let Some((typ, name)) = to.strip_prefix(PENDING).and_then(|t| t.split_once(':')) else {
            continue;
        };
        if rel == MENTIONS {
            mentions.push(Mention {
                typ: typ.into(),
                name: name.into(),
                what: r["what"].as_str().map(str::to_string),
                picked: r["picked"].as_str().map(str::to_string),
            });
        } else if typ == "person" {
            people.push((rel.to_string(), name.to_string()));
        }
    }
    (mentions, people)
}

fn add_relations(vault_root: &Path, path: &str, rels: &[Value]) {
    if rels.is_empty() {
        return;
    }
    if let Err(e) = rewrite::add_evidence(vault_root, path, &json!([]), rels) {
        tracing::warn!(path, error = %e, "linking knowledge to entities failed");
    }
}

fn reindex(ctx: &Ctx) {
    for v in vaults(ctx) {
        for bundle in ["knowledge", "user"] {
            let dir = ctx.paths.vault_root().join(&v);
            if dir.join(bundle).is_dir()
                && let Err(e) = tting_task_manager_vault::okf::write_indexes(&dir, bundle)
            {
                tracing::warn!(vault = v, error = %e, "rebuilding the vault index failed");
            }
        }
    }
}

/// 저장할 차례인 후보와 이미 저장한 지식을 엔티티에 잇는다: 추출이 적어 둔 이름을 엔티티로 가르고, 무엇에 관한 것인지 고른다.
/// 저장하기 전에 이어 두어야 같은 엔티티 · 같은 속성의 앞선 지식을 견줄 수 있고, 파일이 처음부터 그 관계로 쓰인다.
pub async fn settle(ctx: &Ctx, judge: &Judge, max: i64) -> AppResult<LinkReport> {
    let app = ctx.app_sqlite()?;
    let mut rows: Vec<Candidate> = app
        .read(move |c| {
            crate::memory::candidates_where(
                c,
                "status = 'confirmed' AND file_path IS NOT NULL AND instr(relations, ?1) > 0
                 ORDER BY decided_at LIMIT ?2",
                params![PENDING_MARK, max],
            )
        })
        .await?;
    let waiting = crate::memory::ready(app, max).await?;
    rows.extend(
        waiting
            .into_iter()
            .filter(|c| c.relations.to_string().contains(PENDING_MARK)),
    );
    if rows.is_empty() {
        return Ok(LinkReport::default());
    }
    let mut dict = dictionary(ctx, &service::tbox(ctx)?).await;
    let root = ctx.paths.vault_root();
    let sts: Vec<Statement> = rows
        .iter()
        .map(|c| {
            let (mentions, people) = pending_of(c);
            Statement {
                vault: c.vault.clone(),
                typ: c.typ.clone(),
                title: c.title.clone(),
                text: c.body.clone(),
                topic: c.topic.clone(),
                mentions,
                people,
            }
        })
        .collect();
    let (rels, rep) = link_statements(ctx, judge, &mut dict, &sts).await?;
    for (c, rels) in rows.iter().zip(&rels) {
        if let Some(file) = c.file_path.as_deref().filter(|_| c.status == "confirmed") {
            add_relations(&root, &format!("{}/{file}", c.vault), rels);
        }
        let mut kept: Vec<Value> = c
            .relations
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| !r["to"].as_str().is_some_and(crate::topics::is_pending))
            .cloned()
            .collect();
        kept.extend(rels.iter().cloned());
        let (id, text) = (c.id.clone(), Value::Array(kept).to_string());
        app.write(move |tx| {
            tx.execute(
                "UPDATE knowledge_candidates SET relations = ?2 WHERE id = ?1",
                params![id, text],
            )
            .map_err(db_err)
        })
        .await?;
    }
    reindex(ctx);
    Ok(rep)
}

fn tried(ctx: &Ctx) -> BTreeSet<String> {
    std::fs::read_to_string(ctx.paths.runtime_dir().join(TRIED_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_tried(ctx: &Ctx, set: &BTreeSet<String>) -> AppResult<()> {
    let dir = ctx.paths.runtime_dir();
    std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
    std::fs::write(dir.join(TRIED_FILE), serde_json::to_string(set)?).map_err(AppError::internal)
}

fn id_of(n: &KgNode) -> String {
    n.urn_id.clone().unwrap_or_else(|| n.key.clone())
}

fn in_knowledge(n: &KgNode) -> bool {
    n.path
        .as_deref()
        .is_some_and(|p| p.split('/').nth(1) == Some("knowledge"))
}

fn body_of(root: &Path, n: &KgNode) -> String {
    n.path
        .as_deref()
        .and_then(|p| std::fs::read_to_string(root.join(p)).ok())
        .map(|t| tting_task_manager_vault::fm::split(&t).1.trim().to_string())
        .unwrap_or_default()
}

/// 지금 맞는 지식(진술) 가운데 엔티티에 이어지지 않은 것.
fn unlinked(idx: &Indexes, tbox: &TBox, dict: &Dictionary) -> AppResult<(usize, Vec<KgNode>)> {
    let claims: Vec<KgNode> = nodes::of_kind(&idx.graph, "concept")?
        .into_iter()
        .filter(|n| n.typ.as_deref().is_some_and(|t| tbox.is_claim(t)))
        .filter(|n| !n.is_deprecated() && in_knowledge(n))
        .collect();
    let total = claims.len();
    let mut open: Vec<KgNode> = claims
        .into_iter()
        .filter(|n| !is_linked(&n.frontmatter, dict))
        .collect();
    open.sort_by(|a, b| b.ts().cmp(&a.ts()).then_with(|| a.key.cmp(&b.key)));
    Ok((total, open))
}

/// 이미 저장돼 있던 지식을 엔티티에 잇는다. 설정 `knowledge.link_existing` 을 켰을 때만 돌고, 본 것은 다시 보지 않는다.
pub async fn link_existing(ctx: &Ctx, judge: &Judge, max: usize) -> AppResult<LinkReport> {
    let judge = &batch(ctx, judge);
    if !ctx.config().knowledge.link_existing {
        return Ok(LinkReport::default());
    }
    let idx = service::index(ctx)?;
    let tbox = service::tbox(ctx)?;
    let mut dict = dictionary(ctx, &tbox).await;
    let mut seen = tried(ctx);
    let todo: Vec<KgNode> = unlinked(&idx, &tbox, &dict)?
        .1
        .into_iter()
        .filter(|n| !seen.contains(&id_of(n)))
        .take(max)
        .collect();
    if todo.is_empty() {
        return Ok(LinkReport::default());
    }
    let root = ctx.paths.vault_root();
    let mut sts: Vec<Statement> = todo
        .iter()
        .map(|n| Statement {
            vault: n.vault.clone().unwrap_or_default(),
            typ: n.typ.clone().unwrap_or_default(),
            title: n.title.clone().unwrap_or_default(),
            text: body_of(&root, n),
            topic: queries::topic_of(n.path.as_deref()).filter(|t| t != entities::FOLDER),
            ..Default::default()
        })
        .collect();
    let types = entities::types(&tbox);
    let texts: Vec<&str> = sts
        .iter()
        .flat_map(|s| [s.title.as_str(), s.text.as_str()])
        .collect();
    let shown = dict.shown(&texts, SHOWN);
    let input = json!({
        "write_in": ctx.lang_label(),
        "app": APP,
        "known": shown.json(),
        "statements": sts.iter().enumerate().map(|(i, s)| json!({
            "i": i, "type": s.typ, "title": s.title, "text": clip(&s.text, TEXT_CLIP), "topic": s.topic,
        })).collect::<Vec<_>>(),
    });
    let out = judge
        .judge(
            &system(ctx, MENTIONS_SKILL)?,
            &tting_task_manager_scrub::scrub(&input.to_string()),
            &schema::entity_mentions(&types, &ctx.lang_label()),
        )
        .await?;
    for it in out["items"].as_array().into_iter().flatten() {
        let Some(st) = it["i"].as_u64().and_then(|i| sts.get_mut(i as usize)) else {
            continue;
        };
        st.mentions = mentions_of(&tbox, &shown, &it["entities"]);
    }
    let (rels, mut rep) = link_statements(ctx, judge, &mut dict, &sts).await?;
    rep.model_calls += 1;
    for (n, rels) in todo.iter().zip(&rels) {
        if let Some(p) = n.path.as_deref() {
            add_relations(&root, p, rels);
        }
        seen.insert(id_of(n));
    }
    save_tried(ctx, &seen)?;
    reindex(ctx);
    Ok(rep)
}

/// 모델이 낸 엔티티 목록에서 쓸 수 있는 것만 남긴다: 사전에서 고른 `id` 는 그 엔티티의 이름으로, 새 제안은 종류와 이름으로.
pub fn mentions_of(tbox: &TBox, shown: &Shown, v: &Value) -> Vec<Mention> {
    let mut out: Vec<Mention> = Vec::new();
    for e in v.as_array().into_iter().flatten() {
        let known = e["id"].as_str().and_then(|id| shown.pick(id));
        let written = e["name"].as_str().and_then(entities::clean_name);
        let (typ, name, picked) = match (known, written) {
            // 사전에서 골랐는데 글은 다른 이름으로 적었다: 그 이름이 같은 것인지는 뒤에서 판정한다
            (Some((typ, canon)), Some(w)) if entities::norm(&w) != entities::norm(canon) => {
                (typ.to_string(), w, Some(canon.to_string()))
            }
            (Some((typ, canon)), _) => (typ.to_string(), canon.to_string(), None),
            (None, Some(w)) => match e["type"].as_str().filter(|t| entities::is_type(tbox, t)) {
                Some(typ) => (typ.to_string(), w, None),
                None => continue,
            },
            (None, None) => continue,
        };
        let seen = out
            .iter()
            .any(|m| m.typ == typ && entities::norm(&m.name) == entities::norm(&name));
        if out.len() < schema::MAX_MENTIONS && !seen {
            out.push(Mention {
                typ,
                name,
                what: e["what"]
                    .as_str()
                    .filter(|_| known.is_none())
                    .map(str::to_string),
                picked,
            });
        }
    }
    out
}

/// 엔티티마다 그것에 관한 지식의 제목 (새것부터 `KNOWLEDGE_SHOWN` 개). 두 이름이 같은 것인지 가를 근거다.
/// 제목 뒤에 그 지식이 함께 이어진 시스템 · 프로젝트를 적는다: 하는 일이 비슷해도 다른 제품의 것이면 다른 것이다.
fn known_for(ctx: &Ctx, dict: &Dictionary) -> AppResult<KnownFor> {
    let idx = service::index(ctx)?;
    let mut claims: Vec<KgNode> = nodes::of_kind(&idx.graph, "concept")?
        .into_iter()
        .filter(|n| !n.is_deprecated() && in_knowledge(n))
        .collect();
    claims.sort_by(|a, b| b.ts().cmp(&a.ts()).then_with(|| a.key.cmp(&b.key)));
    let mut out = KnownFor::new();
    for n in &claims {
        let Some(title) = n.title.as_deref() else {
            continue;
        };
        let homes: Vec<&Entity> = n.frontmatter["relations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| dict.at(r["to"].as_str()?))
            .map(|i| &dict.entities[i])
            .filter(|e| matches!(e.typ.as_str(), "system" | "project"))
            .collect();
        for urn in crate::entity_keys::about_of(&n.frontmatter) {
            let titles = out.entry(urn.to_string()).or_default();
            if titles.len() < KNOWLEDGE_SHOWN {
                titles.push(with_homes(&clip(title, TITLE_CLIP), &homes, urn));
            }
        }
    }
    Ok(out)
}

fn with_homes(title: &str, homes: &[&Entity], of: &str) -> String {
    let mut names: Vec<&str> = homes
        .iter()
        .filter(|e| e.urn != of)
        .map(|e| e.title.as_str())
        .collect();
    names.dedup();
    if names.is_empty() {
        title.to_string()
    } else {
        format!("{title} [{}]", names.join(", "))
    }
}

/// 같은 종류에서 이름이 포함 관계이거나 뜻이 가까운 엔티티 쌍을 견줘, 같은 것이면 합친다. 합친 수.
/// 드물게 돌고 잘못 합치면 그 지식이 모두 따라 옮겨 가므로 가장 나은 모델(`models.conversation`)에 묻는다.
pub async fn merge_similar(ctx: &Ctx, judge: &Judge, max_pairs: usize) -> AppResult<usize> {
    let judge = &Judge {
        model: ctx.config().models.conversation,
        ..judge.clone()
    };
    let tbox = service::tbox(ctx)?;
    let root = ctx.paths.vault_root();
    let all = vaults(ctx);
    let mut dict = Dictionary::load(&root, &all, &tbox);
    let near = near(ctx, MERGE_NEAR_MIN);
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (i, e) in dict.entities.iter().enumerate() {
        if e.typ == "person" {
            continue;
        }
        let mut others: Vec<usize> = e.names().flat_map(|n| dict.contained(&e.typ, n)).collect();
        if let Some(n) = &near {
            let rest: Vec<(String, Vec<String>)> = dict
                .names_of(&e.typ)
                .into_iter()
                .filter(|(u, _)| u != &e.urn)
                .collect();
            others.extend(
                n.near(&e.title, &rest)
                    .await
                    .iter()
                    .filter_map(|u| dict.at(u)),
            );
        }
        for j in others {
            let o = &dict.entities[j];
            let related = e.part_of.contains(&o.urn) || o.part_of.contains(&e.urn);
            let pair = if e.urn < o.urn {
                (e.urn.clone(), o.urn.clone())
            } else {
                (o.urn.clone(), e.urn.clone())
            };
            if i != j
                && o.typ == e.typ
                && !related
                && !dict.judged_distinct(i, j)
                && !pairs.contains(&pair)
            {
                pairs.push(pair);
            }
        }
    }
    pairs.truncate(max_pairs);
    if pairs.is_empty() {
        return Ok(0);
    }
    let sys = Systems::load(ctx)?;
    let linker = Linker {
        vault_root: &root,
        tbox: &tbox,
        judge,
        vaults: &all,
        resolve_system: &sys.resolve,
        link_system: &sys.link,
        near: None,
    };
    let known = known_for(ctx, &dict)?;
    let merged = linker.merge_pairs(&mut dict, &all, &pairs, &known).await?;
    if merged > 0 {
        reindex(ctx);
    }
    Ok(merged)
}

/// 수집 자료에서 본 사람 가운데 이름이 포함 관계인 쌍을 견줘, 같은 사람이면 한 노드로 합친다. 합친 수.
pub async fn merge_people(ctx: &Ctx, judge: &Judge, max_pairs: usize) -> AppResult<usize> {
    let judge = &batch(ctx, judge);
    let mem = ctx.memory_sqlite()?;
    let cards = people::people(mem).await?;
    let mut dict = Dictionary::default();
    for c in &cards {
        dict.entities.push(Entity {
            urn: c.id.clone(),
            typ: "person".into(),
            title: c.name.clone(),
            aliases: Vec::new(),
            description: Some(c.accounts.join("; ")),
            vault: String::new(),
            path: None,
            home: None,
            part_of: Vec::new(),
            distinct_from: c.distinct_from.clone(),
        });
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (i, a) in cards.iter().enumerate().filter(|(_, a)| !a.roster) {
        for (j, b) in cards.iter().enumerate() {
            let fresh = i != j && (b.roster || i < j) && !dict.judged_distinct(i, j);
            if fresh && entities::name_contains(&a.name, &b.name) && pairs.len() < max_pairs {
                pairs.push((a.id.clone(), b.id.clone()));
            }
        }
    }
    if pairs.is_empty() {
        return Ok(0);
    }
    let tbox = service::tbox(ctx)?;
    let sys = Systems::load(ctx)?;
    let root = ctx.paths.vault_root();
    let all_vaults = vaults(ctx);
    let linker = Linker {
        vault_root: &root,
        tbox: &tbox,
        judge,
        vaults: &all_vaults,
        resolve_system: &sys.resolve,
        link_system: &sys.link,
        near: None,
    };
    let verdicts = linker.compare(&dict, &pairs, &KnownFor::new()).await?;
    let mut gone: BTreeSet<&str> = BTreeSet::new();
    let mut merged = 0;
    for ((a, b), v) in pairs.iter().zip(&verdicts) {
        if gone.contains(a.as_str()) || gone.contains(b.as_str()) {
            continue;
        }
        if v.verdict == "same" && v.sure() {
            people::merge_person(mem, b, a).await?;
            gone.insert(a);
            merged += 1;
        } else {
            people::mark_distinct(mem, a, b).await?;
        }
    }
    Ok(merged)
}

/// 건강검진에 보이는 수: 종류별 엔티티 수와, 엔티티에 이어지지 않은 지식 수.
pub(crate) async fn health(ctx: &Ctx, idx: &Indexes) -> AppResult<Value> {
    let tbox = service::tbox(ctx)?;
    let dict = dictionary(ctx, &tbox).await;
    let mut by_type = serde_json::Map::new();
    for e in dict.entities.iter().filter(|e| e.path.is_some()) {
        let n = by_type.get(&e.typ).and_then(Value::as_u64).unwrap_or(0);
        by_type.insert(e.typ.clone(), json!(n + 1));
    }
    let (claims, open) = unlinked(idx, &tbox, &dict)?;
    let total: u64 = by_type.values().filter_map(Value::as_u64).sum();
    Ok(json!({
        "total": total, "by_type": by_type, "claims": claims, "unlinked_claims": open.len(),
        "link_existing": ctx.config().knowledge.link_existing,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_carries_the_products_its_knowledge_belongs_to() {
        let e = |urn: &str, title: &str| Entity {
            urn: urn.into(),
            typ: "system".into(),
            title: title.into(),
            aliases: Vec::new(),
            description: None,
            vault: String::new(),
            path: None,
            home: None,
            part_of: Vec::new(),
            distinct_from: Vec::new(),
        };
        let (billing, campaign) = (e("u:1", "Billing app"), e("u:2", "Campaign app"));
        assert_eq!(
            with_homes("설정 자리", &[&billing, &campaign], "u:9"),
            "설정 자리 [Billing app, Campaign app]"
        );
        assert_eq!(with_homes("설정 자리", &[&billing], "u:1"), "설정 자리");
    }
}
