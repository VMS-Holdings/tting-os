//! 지식 ↔ 엔티티 잇기 (b08 4 · 5단계). 글에 나온 이름을 사전의 엔티티로 가르고(정확 · 별칭 → 후보 → 모델 판정),
//! 엔티티가 모인 뒤에 지식마다 닫힌 목록에서 `about` · `applies_to` 를 고른다.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use async_trait::async_trait;
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};

use crate::entities::{self, Dictionary, Known, LINKS, MENTIONS, norm};
use crate::memory::Judge;
use crate::ontology::TBox;
use crate::schema::{ENTITY_LINK, ENTITY_RESOLVE};

/// 한 이름에 견주는 후보 수 (b08 5단계: 채널마다 뽑아 합친 뒤 몇 개만 모델에 묻는다).
const CANDIDATES: usize = 4;
const RESOLVE_BATCH: usize = 10;
const LINK_BATCH: usize = 8;
const CLOSED_MAX: usize = 8;
/// 이 확신에 못 미치는 「같다 · 포함한다」는 받지 않는다. 애매하면 합치지 않는다.
const SURE: f64 = 0.75;
/// 한 이름의 후보 가운데 이름이 포함 관계인 것이 차지하는 자리. 나머지는 뜻이 가까운 것의 몫이다.
const CONTAINED: usize = 2;
const TEXT_CLIP: usize = 600;
const SEEN_CLIP: usize = 400;
/// 후보 자리에 적는, 이번에 함께 가르는 앞선 이름의 표시.
const PEER: &str = "peer:";

#[derive(Debug, Clone, PartialEq)]
pub struct Mention {
    pub typ: String,
    /// 글에 적힌 이름.
    pub name: String,
    pub what: Option<String>,
    /// 모델이 사전에서 고른 엔티티의 이름. 글의 이름과 다르면 그 엔티티의 다른 이름인지 판정한다.
    pub picked: Option<String>,
}

/// 엔티티에 이을 지식 한 건.
#[derive(Debug, Clone, Default)]
pub struct Statement {
    pub vault: String,
    pub typ: String,
    pub title: String,
    pub text: String,
    pub topic: Option<String>,
    pub mentions: Vec<Mention>,
    /// 아직 가르지 않은 사람 관계 `(rel, 이름)`.
    pub people: Vec<(String, String)>,
}

/// 뜻이 가까운 엔티티를 찾는 채널. 벡터가 없으면 이름 채널만 쓴다.
#[async_trait]
pub trait Near: Send + Sync {
    /// `others`(같은 종류 엔티티의 urn 과 이름들) 가운데 `name` 과 뜻이 가까운 것의 urn. 가까운 순.
    async fn near(&self, name: &str, others: &[(String, Vec<String>)]) -> Vec<String>;
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct LinkReport {
    pub statements: usize,
    pub linked: usize,
    pub unlinked: usize,
    pub created: usize,
    pub aliased: usize,
    pub parts: usize,
    pub dropped: usize,
    pub model_calls: usize,
}

pub struct Linker<'a> {
    pub vault_root: &'a Path,
    pub vaults: &'a [String],
    pub tbox: &'a TBox,
    pub judge: &'a Judge,
    pub resolve_system: &'a str,
    pub link_system: &'a str,
    pub near: Option<&'a dyn Near>,
}

struct Asked {
    mention: Mention,
    vault: String,
    seen_in: String,
    candidates: Vec<String>,
    /// 이 이름에 이어진 지식의 제목 (이미 있는 엔티티끼리 견줄 때만 안다)
    knowledge: Vec<String>,
}

/// 엔티티(urn)마다 이어진 지식의 제목.
pub(crate) type KnownFor = HashMap<String, Vec<String>>;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Verdict {
    pub verdict: String,
    pub candidate: Option<usize>,
    pub confidence: f64,
}

impl Verdict {
    /// 고른 후보가 있고 확신이 충분한가. 애매한 답은 「다르다」로 친다.
    pub(crate) fn sure(&self) -> bool {
        self.candidate.is_some() && self.confidence >= SURE
    }
}

type Key = (String, String);
type Resolved = HashMap<Key, String>;

fn key_of(m: &Mention) -> Key {
    (m.typ.clone(), norm(&m.name))
}

pub(crate) fn verdicts(out: &Value, n: usize) -> Vec<Verdict> {
    let mut v = vec![
        Verdict {
            verdict: "different".into(),
            candidate: None,
            confidence: 0.0
        };
        n
    ];
    for it in out["items"].as_array().into_iter().flatten() {
        let Some(slot) = it["i"].as_u64().and_then(|i| v.get_mut(i as usize)) else {
            continue;
        };
        *slot = Verdict {
            verdict: it["verdict"].as_str().unwrap_or("different").to_string(),
            candidate: it["candidate"]
                .as_i64()
                .and_then(|c| usize::try_from(c).ok()),
            confidence: it["confidence"].as_f64().unwrap_or(0.0),
        };
    }
    v
}

impl Linker<'_> {
    /// 견줄 후보: 사전에서 이름이 포함 관계이거나 뜻이 가까운 것, 그리고 이번에 함께 가르는 앞선 이름(`peer:<n>`).
    async fn candidates(
        &self,
        dict: &Dictionary,
        m: &Mention,
        asked: &[Asked],
        done: &Resolved,
    ) -> Vec<String> {
        let peers: Vec<(String, Vec<String>)> = asked
            .iter()
            .enumerate()
            .filter(|(_, a)| a.mention.typ == m.typ)
            .map(|(j, a)| (format!("{PEER}{j}"), vec![a.mention.name.clone()]))
            .collect();
        let picked = m
            .picked
            .as_deref()
            .and_then(|p| dict.find(self.tbox, &m.typ, p))
            .map(|e| e.urn.clone());
        let mut out: Vec<String> = picked
            .into_iter()
            .chain(
                dict.contained(&m.typ, &m.name)
                    .into_iter()
                    .map(|i| dict.entities[i].urn.clone()),
            )
            .chain(
                peers
                    .iter()
                    .filter(|(_, names)| entities::name_contains(&names[0], &m.name))
                    .map(|(id, _)| id.clone()),
            )
            .take(CONTAINED)
            .collect();
        if let Some(n) = self.near {
            let mut others = dict.names_of(&m.typ);
            others.extend(peers);
            for u in n.near(&m.name, &others).await {
                if !out.contains(&u) {
                    out.push(u);
                }
            }
        }
        // 앞선 이름이 사전의 후보와 같은 엔티티이면 한 번만 보인다
        let mut seen: HashSet<usize> = HashSet::new();
        out.retain(|c| {
            let named = c
                .strip_prefix(PEER)
                .and_then(|j| asked.get(j.parse::<usize>().ok()?))
                .and_then(
                    |a| match dict.known(self.tbox, &a.mention.typ, &a.mention.name) {
                        Known::Is(i) => Some(i),
                        _ => None,
                    },
                );
            self.candidate_at(dict, asked, done, c)
                .or(named)
                .is_none_or(|at| seen.insert(at))
        });
        out.truncate(CANDIDATES);
        out
    }

    /// 후보가 가리키는 사전의 자리. 앞선 이름이 아직 갈리지 않았으면 `None`.
    fn candidate_at(
        &self,
        dict: &Dictionary,
        asked: &[Asked],
        done: &Resolved,
        c: &str,
    ) -> Option<usize> {
        let urn = match c.strip_prefix(PEER) {
            Some(j) => done.get(&key_of(&asked.get(j.parse::<usize>().ok()?)?.mention))?,
            None => c,
        };
        dict.at(urn)
    }

    /// 사전에 없는 이름을 새 엔티티로 올린다. 파일은 지식이 이 엔티티를 고를 때 생긴다.
    fn make(&self, dict: &mut Dictionary, vault: &str, m: &Mention) -> usize {
        let e = entities::draft(vault, &m.typ, &m.name, m.what.as_deref());
        match dict.at(&e.urn) {
            Some(i) => i,
            None => {
                dict.entities.push(e);
                dict.entities.len() - 1
            }
        }
    }

    /// `asked[from..to]` 를 한 번에 묻는다. 후보가 앞선 이름이면 그 이름을 그대로 보여 준다.
    async fn ask(
        &self,
        dict: &Dictionary,
        asked: &[Asked],
        done: &Resolved,
        known_for: &KnownFor,
        (from, to): (usize, usize),
    ) -> AppResult<Vec<Verdict>> {
        let items: Vec<Value> = asked[from..to]
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let cands: Vec<Value> = a
                    .candidates
                    .iter()
                    .enumerate()
                    .filter_map(|(c, id)| {
                        if let Some(at) = self.candidate_at(dict, asked, done, id) {
                            let e = &dict.entities[at];
                            return Some(json!({"c": c, "name": e.title, "aliases": e.aliases, "description": e.description,
                                               "knowledge": known_for.get(&e.urn)}));
                        }
                        let peer = asked.get(id.strip_prefix(PEER)?.parse::<usize>().ok()?)?;
                        Some(json!({"c": c, "name": peer.mention.name, "aliases": [], "description": peer.mention.what}))
                    })
                    .collect();
                json!({"i": i, "type": a.mention.typ, "name": a.mention.name, "what": a.mention.what,
                       "seen_in": clip(&a.seen_in, SEEN_CLIP), "knowledge": a.knowledge, "candidates": cands})
            })
            .collect();
        let input = tting_task_manager_scrub::scrub(&json!({"items": items}).to_string());
        let out = self
            .judge
            .judge(self.resolve_system, &input, &ENTITY_RESOLVE)
            .await?;
        Ok(verdicts(&out, to - from))
    }

    fn apply(
        &self,
        dict: &mut Dictionary,
        asked: &[Asked],
        at: usize,
        v: &Verdict,
        done: &mut Resolved,
        rep: &mut LinkReport,
    ) -> AppResult<()> {
        let a = &asked[at];
        let key = key_of(&a.mention);
        let holder = match dict.known(self.tbox, &a.mention.typ, &a.mention.name) {
            Known::Is(i) => Some(i),
            _ => None,
        };
        let picked = v
            .candidate
            .and_then(|c| a.candidates.get(c))
            .and_then(|c| self.candidate_at(dict, asked, done, c))
            .filter(|_| v.confidence >= SURE);
        if let (Some(i), "same") = (picked, v.verdict.as_str()) {
            let urn = dict.entities[i].urn.clone();
            match holder {
                // 이 이름을 이미 다른 엔티티가 쓰고 있다: 같은 것의 두 이름이니 그 엔티티를 합친다
                Some(h) if h != i && dict.entities[h].typ == dict.entities[i].typ => {
                    let gone = dict.entities[h].urn.clone();
                    dict.merge(self.vault_root, self.vaults, i, h)?;
                    rep.aliased += 1;
                    for u in done.values_mut().filter(|u| **u == gone) {
                        *u = urn.clone();
                    }
                }
                Some(_) => {}
                None => {
                    let names = [a.mention.name.clone()];
                    if entities::add_names(self.vault_root, &mut dict.entities[i], &names)? {
                        rep.aliased += 1;
                    }
                }
            }
            done.insert(key, urn);
            return Ok(());
        }
        if let Some(h) = holder {
            done.insert(key, dict.entities[h].urn.clone());
            return Ok(());
        }
        let new = self.make(dict, &a.vault, &a.mention);
        done.insert(key, dict.entities[new].urn.clone());
        let part = match (picked, v.verdict.as_str()) {
            (Some(i), "part_of") => dict.set_part_of(self.vault_root, new, i)?,
            (Some(i), "contains") => dict.set_part_of(self.vault_root, i, new)?,
            _ => false,
        };
        rep.parts += usize::from(part);
        // 글 하나만 보고 가른 것이라 「다르다」고 적어 두지 않는다: 하루 한 번 합칠 때 이어진 지식까지 보고 다시 견준다
        Ok(())
    }

    /// 글에 나온 이름을 엔티티로 가른다. 없는 것은 새 엔티티 파일이 된다.
    async fn resolve(
        &self,
        dict: &mut Dictionary,
        sts: &[Statement],
        rep: &mut LinkReport,
    ) -> AppResult<Resolved> {
        let mut done: Resolved = HashMap::new();
        let mut seen: HashSet<Key> = HashSet::new();
        let mut asked: Vec<Asked> = Vec::new();
        for st in sts {
            for m in &st.mentions {
                let key = key_of(m);
                if !seen.insert(key.clone()) {
                    continue;
                }
                let picked = m
                    .picked
                    .as_deref()
                    .and_then(|p| dict.find(self.tbox, &m.typ, p))
                    .map(|e| e.urn.clone());
                match dict.known(self.tbox, &m.typ, &m.name) {
                    // 글의 이름은 이미 한 엔티티인데 모델은 사전의 다른 엔티티라고 짚었다: 같은 것의 두 이름인지 묻는다
                    Known::Is(i) if picked.as_ref().is_some_and(|u| u != &dict.entities[i].urn) => {
                        asked.push(Asked {
                            mention: m.clone(),
                            vault: st.vault.clone(),
                            seen_in: format!("{} — {}", st.title, st.text),
                            candidates: picked.into_iter().collect(),
                            knowledge: Vec::new(),
                        });
                    }
                    Known::Is(i) => {
                        done.insert(key, dict.entities[i].urn.clone());
                    }
                    // 사람은 명부와 수집 자료에서만 온다. 글에 나온 이름만으로 사람을 만들지 않는다
                    Known::Blocked => rep.dropped += 1,
                    Known::No if m.typ == "person" => rep.dropped += 1,
                    Known::No => {
                        let candidates = self.candidates(dict, m, &asked, &done).await;
                        if candidates.is_empty() {
                            let i = self.make(dict, &st.vault, m);
                            done.insert(key, dict.entities[i].urn.clone());
                        } else {
                            asked.push(Asked {
                                mention: m.clone(),
                                vault: st.vault.clone(),
                                seen_in: format!("{} — {}", st.title, st.text),
                                candidates,
                                knowledge: Vec::new(),
                            });
                        }
                    }
                }
            }
        }
        for from in (0..asked.len()).step_by(RESOLVE_BATCH) {
            let to = (from + RESOLVE_BATCH).min(asked.len());
            let vs = self
                .ask(dict, &asked, &done, &HashMap::new(), (from, to))
                .await?;
            rep.model_calls += 1;
            for (at, v) in (from..to).zip(&vs) {
                self.apply(dict, &asked, at, v, &mut done, rep)?;
            }
        }
        Ok(done)
    }

    /// 지식 한 건이 고를 수 있는 엔티티: 글에 나온 것 · 그것이 속한 것 · 주제와 이름이 같은 프로젝트.
    fn closed(&self, dict: &Dictionary, st: &Statement, done: &Resolved) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        let push = |i: usize, out: &mut Vec<usize>| {
            if !out.contains(&i) {
                out.push(i);
            }
        };
        for m in &st.mentions {
            let Some(i) = done.get(&key_of(m)).and_then(|u| dict.at(u)) else {
                continue;
            };
            push(i, &mut out);
            for p in &dict.entities[i].part_of {
                if let Some(pi) = dict.at(p) {
                    push(pi, &mut out);
                }
            }
        }
        if let Some(Known::Is(i)) = st
            .topic
            .as_deref()
            .map(|t| dict.known(self.tbox, "project", t))
        {
            push(i, &mut out);
        }
        out.truncate(CLOSED_MAX);
        out
    }

    async fn choose(
        &self,
        dict: &Dictionary,
        chunk: &[(&Statement, Vec<usize>)],
    ) -> AppResult<Vec<(Vec<usize>, Vec<usize>)>> {
        let statements: Vec<Value> = chunk
            .iter()
            .enumerate()
            .map(|(i, (st, closed))| {
                let list: Vec<Value> = closed
                    .iter()
                    .enumerate()
                    .map(|(e, &at)| {
                        let x = &dict.entities[at];
                        json!({"e": e, "type": x.typ, "name": x.title, "description": x.description})
                    })
                    .collect();
                json!({"i": i, "type": st.typ, "title": st.title, "text": clip(&st.text, TEXT_CLIP),
                       "topic": st.topic, "entities": list})
            })
            .collect();
        let input = tting_task_manager_scrub::scrub(&json!({"statements": statements}).to_string());
        let out = self
            .judge
            .judge(self.link_system, &input, &ENTITY_LINK)
            .await?;
        let mut picks: Vec<(Vec<usize>, Vec<usize>)> = vec![Default::default(); chunk.len()];
        for it in out["items"].as_array().into_iter().flatten() {
            let Some(i) = it["i"]
                .as_u64()
                .map(|i| i as usize)
                .filter(|&i| i < chunk.len())
            else {
                continue;
            };
            let closed = &chunk[i].1;
            let list = |k: &str| -> Vec<usize> {
                let mut v: Vec<usize> = Vec::new();
                for at in it[k]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.as_u64().and_then(|e| closed.get(e as usize)).copied())
                {
                    if !v.contains(&at) {
                        v.push(at);
                    }
                }
                v
            };
            let about = list("about");
            let applies = list("applies_to")
                .into_iter()
                .filter(|a| !about.contains(a))
                .collect();
            picks[i] = (about, applies);
        }
        Ok(picks)
    }

    fn applies_here(&self, typ: &str) -> bool {
        let domain = &self.tbox.relations["applies_to"].domain;
        domain.is_empty() || domain.iter().any(|d| self.tbox.is_a(typ, d))
    }

    /// 지식마다 머리말에 더할 관계(urn). 엔티티를 못 고른 지식은 `about` · `applies_to` 없이 돌아온다.
    pub async fn run(
        &self,
        dict: &mut Dictionary,
        sts: &[Statement],
    ) -> AppResult<(Vec<Vec<Value>>, LinkReport)> {
        let mut rep = LinkReport {
            statements: sts.len(),
            ..Default::default()
        };
        let had: HashSet<String> = dict.entities.iter().map(|e| e.urn.clone()).collect();
        let done = self.resolve(dict, sts, &mut rep).await?;
        let closed: Vec<Vec<usize>> = sts.iter().map(|st| self.closed(dict, st, &done)).collect();
        let asking: Vec<(usize, (&Statement, Vec<usize>))> = sts
            .iter()
            .zip(&closed)
            .enumerate()
            .filter(|(_, (_, c))| !c.is_empty())
            .map(|(i, (st, c))| (i, (st, c.clone())))
            .collect();
        let mut picks: Vec<(Vec<usize>, Vec<usize>)> = vec![Default::default(); sts.len()];
        for chunk in asking.chunks(LINK_BATCH) {
            let only: Vec<(&Statement, Vec<usize>)> =
                chunk.iter().map(|(_, x)| x.clone()).collect();
            let got = self.choose(dict, &only).await?;
            rep.model_calls += 1;
            for ((i, _), p) in chunk.iter().zip(got) {
                picks[*i] = p;
            }
        }
        let mut chosen: Vec<Vec<(String, usize)>> = Vec::new();
        for ((st, closed), (about, applies)) in sts.iter().zip(&closed).zip(picks) {
            let mut rows: Vec<(String, usize)> = Vec::new();
            let scope = if self.applies_here(&st.typ) {
                "applies_to"
            } else {
                "about"
            };
            for i in about {
                rows.push(("about".into(), i));
            }
            for i in applies {
                if !rows.iter().any(|(_, at)| *at == i) {
                    rows.push((scope.into(), i));
                }
            }
            if rows.is_empty() {
                rep.unlinked += 1;
            } else {
                rep.linked += 1;
            }
            let mentioned: BTreeSet<usize> = st
                .mentions
                .iter()
                .filter_map(|m| done.get(&key_of(m)).and_then(|u| dict.at(u)))
                .filter(|i| closed.contains(i))
                .collect();
            for i in mentioned {
                if !rows.iter().any(|(_, at)| *at == i) {
                    rows.push((MENTIONS.into(), i));
                }
            }
            for (rel, name) in &st.people {
                if let Known::Is(i) = dict.known(self.tbox, "person", name)
                    && dict.entities[i].typ == "person"
                {
                    rows.push((rel.clone(), i));
                }
            }
            chosen.push(rows);
        }
        // 지식이 고른 엔티티와 그것이 속한 엔티티만 파일이 된다. 스쳐 나온 이름은 엔티티로 남기지 않는다
        for (st, rows) in sts.iter().zip(&chosen) {
            for (_, i) in rows.iter().filter(|(rel, _)| rel != MENTIONS) {
                let whole: Vec<usize> = dict.entities[*i]
                    .part_of
                    .iter()
                    .filter_map(|p| dict.at(p))
                    .collect();
                for at in whole.into_iter().chain([*i]) {
                    let made =
                        entities::materialize(self.vault_root, &st.vault, &mut dict.entities[at])?;
                    rep.created += usize::from(made && !had.contains(&dict.entities[at].urn));
                }
            }
        }
        let mut out: Vec<Vec<Value>> = Vec::new();
        for rows in chosen {
            let mut rels: Vec<Value> = Vec::new();
            for (rel, i) in rows {
                let row = json!({"rel": rel, "to": dict.entities[i].urn});
                if dict.entities[i].path.is_some() && !rels.contains(&row) {
                    rels.push(row);
                }
            }
            out.push(rels);
        }
        Ok((out, rep))
    }
}

impl Linker<'_> {
    /// 사전에 있는 쌍(urn)마다 앞의 것이 뒤의 것과 같은지 묻는다. 답은 쌍과 같은 차례다.
    pub(crate) async fn compare(
        &self,
        dict: &Dictionary,
        pairs: &[(String, String)],
        known_for: &KnownFor,
    ) -> AppResult<Vec<Verdict>> {
        let mut out = Vec::new();
        for chunk in pairs.chunks(RESOLVE_BATCH) {
            let asked: Vec<Asked> = chunk
                .iter()
                .filter_map(|(a, b)| Some((&dict.entities[dict.at(a)?], b)))
                .map(|(e, b)| Asked {
                    mention: Mention {
                        typ: e.typ.clone(),
                        name: e.title.clone(),
                        what: e.description.clone(),
                        picked: None,
                    },
                    vault: e.vault.clone(),
                    seen_in: e.aliases.join(", "),
                    candidates: vec![b.clone()],
                    knowledge: known_for.get(&e.urn).cloned().unwrap_or_default(),
                })
                .collect();
            if asked.len() != chunk.len() {
                return Err(AppError::invalid(
                    "compared entity is not in the dictionary",
                ));
            }
            out.extend(
                self.ask(dict, &asked, &HashMap::new(), known_for, (0, asked.len()))
                    .await?,
            );
        }
        Ok(out)
    }

    /// 이미 있는 엔티티 쌍(urn)을 견줘 같은 것은 합치고, 포함 관계는 적고, 다른 것은 다시 묻지 않게 적어 둔다. 합친 수.
    pub(crate) async fn merge_pairs(
        &self,
        dict: &mut Dictionary,
        vaults: &[String],
        pairs: &[(String, String)],
        known_for: &KnownFor,
    ) -> AppResult<usize> {
        let mut merged = 0;
        let verdicts = self.compare(dict, pairs, known_for).await?;
        for ((a, b), v) in pairs.iter().zip(&verdicts) {
            let (Some(ia), Some(ib)) = (dict.at(a), dict.at(b)) else {
                continue;
            };
            match (v.verdict.as_str(), v.sure()) {
                ("same", true) => {
                    let used = |i| dict.refs(self.vault_root, vaults, i);
                    let (winner, loser) = if used(ib) > used(ia) {
                        (ib, ia)
                    } else {
                        (ia, ib)
                    };
                    dict.merge(self.vault_root, vaults, winner, loser)?;
                    merged += 1;
                }
                (verdict, sure) => {
                    if sure && verdict == "part_of" {
                        dict.set_part_of(self.vault_root, ia, ib)?;
                    } else if sure && verdict == "contains" {
                        dict.set_part_of(self.vault_root, ib, ia)?;
                    }
                    // 이어진 지식까지 보고 견준 것이다: 확신이 낮은 「같다」도 다른 것으로 적어 더 묻지 않는다
                    dict.set_distinct(self.vault_root, ia, ib)?;
                }
            }
        }
        Ok(merged)
    }
}

/// 머리말의 관계 가운데 엔티티로 이어진 것이 있는가.
pub(crate) fn is_linked(frontmatter: &Value, dict: &Dictionary) -> bool {
    frontmatter["relations"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|r| {
            r["rel"].as_str().is_some_and(|rel| LINKS.contains(&rel))
                && r["to"].as_str().is_some_and(|to| dict.at(to).is_some())
        })
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tting_task_manager_base::chat_models::Engine;
    use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};

    use super::*;
    use crate::ontology::repo_tbox;

    /// 스키마를 보고 답하는 가짜 모델. 받은 입력을 적어 둔다.
    struct Fake {
        resolve: fn(&Value) -> Value,
        link: fn(&Value) -> Value,
        seen: Mutex<Vec<Value>>,
    }

    #[async_trait]
    impl JsonModel for Fake {
        async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
            let input: Value = serde_json::from_str(c.input).unwrap();
            self.seen.lock().unwrap().push(input.clone());
            let value = if c.schema.to_string().contains("verdict") {
                (self.resolve)(&input)
            } else {
                (self.link)(&input)
            };
            Ok(ModelOutput {
                value,
                cost_usd: 0.0,
                engine: Engine::Claude,
            })
        }
    }

    struct NearBy(Vec<(&'static str, String)>);

    #[async_trait]
    impl Near for NearBy {
        async fn near(&self, name: &str, _others: &[(String, Vec<String>)]) -> Vec<String> {
            self.0
                .iter()
                .filter(|(n, _)| *n == name)
                .map(|(_, u)| u.clone())
                .collect()
        }
    }

    fn judge(f: Arc<Fake>) -> Judge {
        Judge {
            runner: f,
            model: String::new(),
            timeout: std::time::Duration::from_secs(5),
            language: String::new(),
        }
    }

    fn m(typ: &str, name: &str) -> Mention {
        Mention {
            typ: typ.into(),
            name: name.into(),
            what: None,
            picked: None,
        }
    }

    fn st(title: &str, typ: &str, mentions: Vec<Mention>) -> Statement {
        Statement {
            vault: "work".into(),
            typ: typ.into(),
            title: title.into(),
            text: title.into(),
            topic: Some("ads-billing".into()),
            mentions,
            people: Vec::new(),
        }
    }

    /// 한국어 이름은 같은 것, 큐는 부분, v2 는 확신이 낮은 「같다」.
    fn resolve(input: &Value) -> Value {
        let items: Vec<Value> = input["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|it| {
                let (verdict, confidence) = match it["name"].as_str().unwrap() {
                    "리포트 내보내기" => ("same", 0.95),
                    "Report exporter queue" => ("part_of", 0.9),
                    "Report exporter v2" => ("same", 0.5),
                    _ => ("different", 0.9),
                };
                json!({"i": it["i"], "verdict": verdict, "candidate": 0, "confidence": confidence})
            })
            .collect();
        json!({"items": items})
    }

    /// 목록의 첫 엔티티가 `about`, 프로젝트가 `applies_to`.
    fn link(input: &Value) -> Value {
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
    }

    #[tokio::test]
    async fn names_become_entities_and_statements_pick_from_the_closed_list() {
        let (d, t) = (tempfile::tempdir().unwrap(), repo_tbox());
        let root = d.path();
        let vaults = vec!["work".to_string()];
        let exporter = entities::create(root, "work", "system", "Report exporter", None).unwrap();
        entities::create(root, "work", "project", "ads-billing", None).unwrap();
        let people = vec![entities::Entity {
            urn: "unv:person:0123456789ab".into(),
            typ: "person".into(),
            title: "Dana Kim".into(),
            aliases: vec!["dana".into()],
            description: None,
            vault: "work".into(),
            path: None,
            home: None,
            part_of: Vec::new(),
            distinct_from: Vec::new(),
        }];
        let mut dict = Dictionary::load(root, &vaults, &t).with_people(people);

        let fake = Arc::new(Fake {
            resolve,
            link,
            seen: Mutex::new(Vec::new()),
        });
        let j = judge(fake.clone());
        let near = NearBy(vec![("리포트 내보내기", exporter.urn.clone())]);
        let linker = Linker {
            vault_root: root,
            tbox: &t,
            judge: &j,
            resolve_system: "resolve",
            link_system: "link",
            near: Some(&near),
            vaults: &vaults,
        };
        let mut asked_by_dana = st(
            "내보내기 시각은 09:00",
            "rule",
            vec![m("system", "리포트 내보내기")],
        );
        asked_by_dana.people = vec![
            ("requested_by".into(), "dana".into()),
            ("decided_by".into(), "Nobody Known".into()),
        ];
        let mut sts = vec![
            asked_by_dana,
            st(
                "큐는 세 번까지 다시 넣는다",
                "rule",
                vec![
                    m("system", "Report exporter queue"),
                    m("system", "REPORT EXPORTER"),
                ],
            ),
            st(
                "v2 는 CSV 만 낸다",
                "fact",
                vec![m("system", "Report exporter v2"), m("dataset", "Dana Kim")],
            ),
            st(
                "청구서 표는 매일 비운다",
                "analysis",
                vec![m("dataset", "invoice_daily"), m("person", "Somebody Else")],
            ),
            st("점심은 12시", "fact", Vec::new()),
        ];
        sts[4].topic = None;
        let (rels, rep) = linker.run(&mut dict, &sts).await.unwrap();

        let urn = |name: &str| {
            let Known::Is(i) = dict.known(&t, "system", name) else {
                panic!("{name}")
            };
            dict.entities[i].urn.clone()
        };
        let project = urn("ads-billing");
        assert_eq!(
            urn("리포트 내보내기"),
            exporter.urn,
            "뜻이 가까운 후보를 같은 것으로 판정하면 별칭이 된다"
        );
        let queue = urn("Report exporter queue");
        let v2 = urn("Report exporter v2");
        assert_ne!(v2, exporter.urn, "확신이 낮으면 합치지 않는다");
        let dana = "unv:person:0123456789ab";
        assert_eq!(
            rels[0],
            vec![
                json!({"rel": "about", "to": exporter.urn}),
                json!({"rel": "applies_to", "to": project}),
                json!({"rel": "requested_by", "to": dana}),
            ]
        );
        assert_eq!(
            rels[1],
            vec![
                json!({"rel": "about", "to": queue}),
                json!({"rel": "applies_to", "to": project}),
                json!({"rel": "mentions", "to": exporter.urn}),
            ],
            "고르지 않은 것은 mentions 로 남는다"
        );
        assert_eq!(
            rels[2],
            vec![
                json!({"rel": "about", "to": v2}),
                json!({"rel": "applies_to", "to": project})
            ]
        );
        let invoice = urn("invoice_daily");
        assert_eq!(
            rels[3],
            vec![
                json!({"rel": "about", "to": invoice}),
                json!({"rel": "about", "to": project})
            ],
            "applies_to 를 쓸 수 없는 종류는 about 으로 잇는다"
        );
        assert!(rels[4].is_empty());
        assert_eq!(
            rep,
            LinkReport {
                statements: 5,
                linked: 4,
                unlinked: 1,
                created: 3,
                aliased: 1,
                parts: 1,
                dropped: 2,
                model_calls: 2
            }
        );

        let dict = Dictionary::load(root, &vaults, &t);
        let at = |u: &str| &dict.entities[dict.at(u).unwrap()];
        assert_eq!(at(&exporter.urn).aliases, vec!["리포트 내보내기"]);
        assert_eq!(at(&queue).part_of, vec![exporter.urn.clone()]);
        assert!(
            at(&queue).distinct_from.is_empty() && at(&v2).distinct_from.is_empty(),
            "글 하나만 보고 가른 것은 다르다고 적어 두지 않는다"
        );
        assert_eq!(
            at(dana).path.as_deref(),
            Some("work/knowledge/entities/person-dana-kim.md")
        );
        let seen = fake.seen.lock().unwrap();
        assert_eq!(
            seen[0]["items"].as_array().unwrap().len(),
            3,
            "후보가 있는 이름만 묻는다"
        );
        assert_eq!(
            seen[0]["items"][0]["candidates"][0]["name"],
            "Report exporter"
        );
        let closed = seen[1]["statements"][1]["entities"].as_array().unwrap();
        assert_eq!(
            closed.len(),
            3,
            "부분이 속한 것과 주제의 프로젝트가 목록에 든다: {closed:?}"
        );
        let fm = json!({"relations": rels[0]});
        assert!(
            is_linked(&fm, &dict)
                && !is_linked(
                    &json!({"relations": [{"rel": "mentions", "to": queue}]}),
                    &dict
                )
        );
    }
    /// 같은 회차에 함께 나온 두 이름도 서로 견준다: 뒤의 이름이 앞의 이름과 같으면 한 엔티티의 별칭이 된다.
    #[tokio::test]
    async fn names_seen_in_the_same_pass_are_compared_with_each_other() {
        fn resolve(input: &Value) -> Value {
            let items: Vec<Value> = input["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|it| match it["name"].as_str().unwrap() {
                    "alert bot" => {
                        assert_eq!(it["candidates"][0]["name"], "Slack alert bot");
                        json!({"i": it["i"], "verdict": "same", "candidate": 0, "confidence": 0.9})
                    }
                    _ => json!({"i": it["i"], "verdict": "different", "candidate": -1, "confidence": 0.9}),
                })
                .collect();
            json!({"items": items})
        }
        let (d, t) = (tempfile::tempdir().unwrap(), repo_tbox());
        let root = d.path();
        let exporter = entities::create(root, "work", "system", "Report exporter", None).unwrap();
        let vaults = vec!["work".to_string()];
        let mut dict = Dictionary::load(root, &vaults, &t);
        let fake = Arc::new(Fake {
            resolve,
            link,
            seen: Mutex::new(Vec::new()),
        });
        let j = judge(fake.clone());
        let near = NearBy(vec![("Slack alert bot", exporter.urn.clone())]);
        let linker = Linker {
            vault_root: root,
            tbox: &t,
            judge: &j,
            resolve_system: "resolve",
            link_system: "link",
            near: Some(&near),
            vaults: &vaults,
        };
        let sts = vec![
            st(
                "알림 형식",
                "decision",
                vec![m("system", "Slack alert bot")],
            ),
            st("조용한 시간", "fact", vec![m("system", "alert bot")]),
        ];
        let (rels, rep) = linker.run(&mut dict, &sts).await.unwrap();
        assert_eq!((rep.created, rep.aliased), (1, 1), "{rep:?}");
        assert_eq!(rels[0][0], rels[1][0], "두 지식이 같은 엔티티에 이어진다");
        let bot = dict.find(&t, "system", "alert bot").unwrap();
        assert_eq!(
            (bot.title.as_str(), bot.aliases.as_slice()),
            ("Slack alert bot", &["alert bot".to_string()][..])
        );
    }
    /// 글이 「이름을 바꿨다」고 말하면 두 이름은 한 엔티티가 된다: 옛 이름의 엔티티는 합쳐지고, 그 지식도 따라온다.
    #[tokio::test]
    async fn a_renamed_thing_becomes_one_entity() {
        fn resolve(input: &Value) -> Value {
            let it = &input["items"][0];
            assert_eq!(it["name"], "Old exporter");
            assert_eq!(it["candidates"][0]["name"], "Report exporter");
            assert!(
                it["seen_in"].as_str().unwrap().contains("이름을 바꿨다"),
                "{it}"
            );
            json!({"items": [{"i": 0, "verdict": "same", "candidate": 0, "confidence": 0.95}]})
        }
        let (d, t) = (tempfile::tempdir().unwrap(), repo_tbox());
        let root = d.path();
        let vaults = vec!["work".to_string()];
        let new = entities::create(root, "work", "system", "Report exporter", None).unwrap();
        let old = entities::create(root, "work", "system", "Old exporter", None).unwrap();
        std::fs::create_dir_all(root.join("work/knowledge/ads-billing")).unwrap();
        let rule = root.join("work/knowledge/ads-billing/rule.md");
        std::fs::write(&rule, format!("---\ntype: rule\nid: rule\ntitle: 내보내기 시각\nrelations:\n- rel: about\n  to: {}\n---\n\n09:00\n", old.urn)).unwrap();
        let mut dict = Dictionary::load(root, &vaults, &t);
        let fake = Arc::new(Fake {
            resolve,
            link,
            seen: Mutex::new(Vec::new()),
        });
        let j = judge(fake.clone());
        let linker = Linker {
            vault_root: root,
            vaults: &vaults,
            tbox: &t,
            judge: &j,
            resolve_system: "resolve",
            link_system: "link",
            near: None,
        };
        let mut renamed = st("이름 변경", "decision", vec![m("system", "Old exporter")]);
        renamed.text = "Old exporter 를 Report exporter 로 이름을 바꿨다.".into();
        renamed.mentions[0].picked = Some("Report exporter".into());
        let (rels, rep) = linker.run(&mut dict, &[renamed]).await.unwrap();
        assert_eq!(rep.aliased, 1, "{rep:?}");
        assert_eq!(rels[0][0], json!({"rel": "about", "to": new.urn}));
        let one = dict.find(&t, "system", "Old exporter").unwrap();
        assert_eq!(
            (one.urn.as_str(), one.aliases.as_slice()),
            (new.urn.as_str(), &["Old exporter".to_string()][..])
        );
        assert!(
            std::fs::read_to_string(&rule).unwrap().contains(&new.urn),
            "옛 이름에 이어진 지식이 따라온다"
        );
        let gone = std::fs::read_to_string(root.join(old.path.unwrap())).unwrap();
        assert!(
            gone.contains("status: deprecated") && gone.contains("rel: duplicate_of"),
            "{gone}"
        );
    }
}
