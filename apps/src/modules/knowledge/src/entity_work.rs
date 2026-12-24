//! 엔티티 층이 도는 자리: 저장한 지식 잇기(저장할 때마다) · 이미 있던 지식 잇기(켰을 때만) · 비슷한 엔티티 합치기(하루 한 번).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

use crate::entities::{self, Dictionary, Entity, MENTIONS, PENDING};
use crate::entity_link::{LinkReport, Linker, Mention, Near, Statement, is_linked};
use crate::memory::{Candidate, Judge};
use crate::nodes::{self, KgNode};
use crate::ontology::TBox;
use crate::{embed, queries, rewrite, schema, service};

const RESOLVE_SKILL: &str = "knowledge/entity-resolve";
const LINK_SKILL: &str = "knowledge/entity-link";
const MENTIONS_SKILL: &str = "knowledge/entity-mentions";
/// 후보의 관계 JSON 에서 아직 가르지 않은 대상을 찾는 글자.
const PENDING_MARK: &str = "\"to\":\"?";
const NEAR_TOP: usize = 6;
/// 이름 한 줄과 엔티티 글의 코사인이 이보다 낮으면 후보로도 올리지 않는다.
const NEAR_MIN: f32 = 0.6;
const SHOWN: usize = 60;
const TEXT_CLIP: usize = 600;
const TRIED_FILE: &str = "entity-linked.json";

fn system(ctx: &Ctx, skill: &str) -> AppResult<String> {
    ctx.skills.get().render(
        skill,
        "system",
        &tting_task_manager_skills::slots! {"language" => ctx.lang_label()},
    )
}

fn vaults(ctx: &Ctx) -> Vec<String> {
    ctx.config().vaults.keys().cloned().collect()
}

type PersonRow = (String, Option<String>, String, String);

/// 설정의 사람 · 프로젝트와 수집 자료의 사람. 파일이 없어도 사전에 들어, 지식이 가리킬 때 파일이 생긴다.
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

pub(crate) async fn dictionary(ctx: &Ctx, tbox: &TBox) -> Dictionary {
    let d = Dictionary::load(&ctx.paths.vault_root(), &vaults(ctx), tbox);
    d.with_people(configured(ctx).await)
}

/// 벡터 색인에서 뜻이 가까운 엔티티를 찾는다.
struct KgNear {
    idx: Arc<Indexes>,
    cfg: EmbeddingSettings,
    models: PathBuf,
    model: String,
}

#[async_trait]
impl Near for KgNear {
    async fn near(&self, typ: &str, name: &str) -> Vec<String> {
        let text = format!("[{typ}] {name}");
        let Some((model, vecs)) =
            embed::try_embed_texts(&self.cfg, &self.models, &[text], embed::REALTIME_TIMEOUT).await
        else {
            return Vec::new();
        };
        if model != self.model {
            return Vec::new();
        }
        let keys: Vec<String> = self
            .idx
            .vectors
            .nearest(&vecs[0], NEAR_TOP)
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, sim)| *sim >= NEAR_MIN)
            .map(|(k, _)| k)
            .collect();
        let found = nodes::get_many(&self.idx.graph, &keys).unwrap_or_default();
        keys.iter()
            .filter_map(|k| found.iter().find(|n| &n.key == k))
            .filter(|n| n.typ.as_deref() == Some(typ))
            .filter_map(|n| n.urn_id.clone())
            .collect()
    }
}

fn near(ctx: &Ctx) -> Option<KgNear> {
    let set = tting_task_manager_index::index_set(ctx)?;
    Some(KgNear {
        model: set.embedding_model()?.to_string(),
        idx: set.current().ok()?,
        cfg: ctx.config().embeddings,
        models: ctx.paths.embed_models_dir(),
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

/// 방금 저장한 지식을 엔티티에 잇는다. 추출이 적어 둔 이름을 엔티티로 가르고, 지식마다 무엇에 관한 것인지 고른다.
pub async fn settle(ctx: &Ctx, judge: &Judge, max: i64) -> AppResult<LinkReport> {
    let app = ctx.app_sqlite()?;
    let rows: Vec<Candidate> = app
        .read(move |c| {
            crate::memory::candidates_where(
                c,
                "status = 'confirmed' AND file_path IS NOT NULL AND instr(relations, ?1) > 0
                 ORDER BY decided_at LIMIT ?2",
                params![PENDING_MARK, max],
            )
        })
        .await?;
    if rows.is_empty() {
        return Ok(LinkReport::default());
    }
    let tbox = service::tbox(ctx)?;
    let sys = Systems::load(ctx)?;
    let mut dict = dictionary(ctx, &tbox).await;
    let root = ctx.paths.vault_root();
    let near = near(ctx);
    let linker = Linker {
        vault_root: &root,
        tbox: &tbox,
        judge,
        resolve_system: &sys.resolve,
        link_system: &sys.link,
        near: near.as_ref().map(|n| n as &dyn Near),
    };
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
    let (rels, rep) = linker.run(&mut dict, &sts).await?;
    for (c, rels) in rows.iter().zip(&rels) {
        let path = format!("{}/{}", c.vault, c.file_path.as_deref().unwrap_or_default());
        add_relations(&root, &path, rels);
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
    let input = json!({
        "write_in": ctx.lang_label(),
        "known": dict.shown(SHOWN),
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
        st.mentions = mentions_of(&tbox, &it["entities"]);
    }
    let sys = Systems::load(ctx)?;
    let near = near(ctx);
    let linker = Linker {
        vault_root: &root,
        tbox: &tbox,
        judge,
        resolve_system: &sys.resolve,
        link_system: &sys.link,
        near: near.as_ref().map(|n| n as &dyn Near),
    };
    let (rels, mut rep) = linker.run(&mut dict, &sts).await?;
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

/// 모델이 낸 `[{type, name, what}]` 에서 엔티티 종류와 쓸 수 있는 이름만 남긴다.
pub(crate) fn mentions_of(tbox: &TBox, v: &Value) -> Vec<Mention> {
    let mut out: Vec<Mention> = Vec::new();
    for e in v.as_array().into_iter().flatten() {
        let (Some(typ), Some(name)) = (
            e["type"].as_str().filter(|t| entities::is_type(tbox, t)),
            e["name"].as_str().and_then(entities::clean_name),
        ) else {
            continue;
        };
        if out.len() < schema::MAX_MENTIONS
            && !out
                .iter()
                .any(|m| m.typ == typ && entities::norm(&m.name) == entities::norm(&name))
        {
            out.push(Mention {
                typ: typ.into(),
                name,
                what: e["what"].as_str().map(str::to_string),
            });
        }
    }
    out
}

/// 같은 종류에서 이름이 포함 관계이거나 뜻이 가까운 엔티티 쌍을 견줘, 같은 것이면 합친다. 합친 수.
pub async fn merge_similar(ctx: &Ctx, judge: &Judge, max_pairs: usize) -> AppResult<usize> {
    let tbox = service::tbox(ctx)?;
    let root = ctx.paths.vault_root();
    let all = vaults(ctx);
    let mut dict = Dictionary::load(&root, &all, &tbox);
    let near = near(ctx);
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (i, e) in dict.entities.iter().enumerate() {
        if e.typ == "person" {
            continue;
        }
        let mut others: Vec<usize> = e.names().flat_map(|n| dict.contained(&e.typ, n)).collect();
        if let Some(n) = &near {
            others.extend(
                n.near(&e.typ, &e.title)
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
        resolve_system: &sys.resolve,
        link_system: &sys.link,
        near: None,
    };
    let merged = linker.merge_pairs(&mut dict, &all, &pairs).await?;
    if merged > 0 {
        reindex(ctx);
    }
    Ok(merged)
}

/// 수집 자료에서 본 사람 가운데 이름이 포함 관계인 쌍을 견줘, 같은 사람이면 한 노드로 합친다. 합친 수.
pub async fn merge_people(ctx: &Ctx, judge: &Judge, max_pairs: usize) -> AppResult<usize> {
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
    let linker = Linker {
        vault_root: &root,
        tbox: &tbox,
        judge,
        resolve_system: &sys.resolve,
        link_system: &sys.link,
        near: None,
    };
    let verdicts = linker.compare(&dict, &pairs).await?;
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
