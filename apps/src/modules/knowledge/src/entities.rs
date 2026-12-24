//! 엔티티 사전 (b08 4 · 5단계). vault 의 엔티티 파일이 정본이다: 종류마다 영구 urn · 제목 · 별칭 · 설명.
//! 같은 것의 다른 이름은 그 파일의 `aliases` 에 모으고, 합치는 것은 같은 종류 안에서만 한다.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use serde_json::{Value, json};
use serde_yaml::Mapping;
use tting_task_manager_base::hash::urn_id;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_vault::{fm, okf, write};

use crate::ontology::TBox;

pub(crate) const FOLDER: &str = "entities";
pub(crate) const MENTIONS: &str = "mentions";
pub(crate) const PART_OF: &str = "part_of";
pub(crate) const DUPLICATE_OF: &str = "duplicate_of";
/// 지식이 엔티티에 이어졌다고 세는 관계.
pub(crate) const LINKS: [&str; 2] = ["about", "applies_to"];
/// 후보에 적어 둔, 아직 엔티티로 가르지 않은 대상의 앞 글자.
pub(crate) const PENDING: char = '?';
const NAME_MAX: usize = 80;
const DESCRIPTION_MAX: usize = 160;
const ALIASES_MAX: usize = 24;

#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    pub urn: String,
    pub typ: String,
    pub title: String,
    pub aliases: Vec<String>,
    pub description: Option<String>,
    pub vault: String,
    /// vault 루트 기준 경로. 수집 자료에서만 본 사람은 지식에 이어질 때 파일이 생긴다.
    pub path: Option<String>,
    /// 파일이 생길 자리와 문서 id (vault 기준). 명부 사람은 `user/<handle>/profile.md` 다.
    pub home: Option<(String, String)>,
    pub part_of: Vec<String>,
    pub distinct_from: Vec<String>,
}

impl Entity {
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.title.as_str()).chain(self.aliases.iter().map(String::as_str))
    }
}

pub(crate) fn is_type(tbox: &TBox, typ: &str) -> bool {
    typ != "entity" && tbox.is_a(typ, "entity")
}

pub(crate) fn types(tbox: &TBox) -> Vec<String> {
    tbox.class_order
        .iter()
        .filter(|c| is_type(tbox, c))
        .cloned()
        .collect()
}

/// 엔티티 이름으로 쓸 수 있는 글만 남긴다. 티켓 번호 · 주소 · 글자 없는 것은 이름이 아니다.
pub(crate) fn clean_name(raw: &str) -> Option<String> {
    let s = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | '「' | '」' | '“' | '”' | '@'))
        .trim();
    let ok = !s.is_empty()
        && s.chars().count() <= NAME_MAX
        && !s.contains("://")
        && !okf::looks_like_ticket(s)
        && s.chars().any(char::is_alphabetic);
    ok.then(|| s.to_string())
}

pub(crate) fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn tokens(s: &str) -> BTreeSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// 이름 낱말이 한쪽에 다 들어 있거나(`billing` ⊂ `ads-billing`), 붙여 쓴 이름이 다른 이름 안에 들어 있다.
pub(crate) fn name_contains(a: &str, b: &str) -> bool {
    let (na, nb) = (norm(a), norm(b));
    let (short, long) = if na.chars().count() <= nb.chars().count() {
        (&na, &nb)
    } else {
        (&nb, &na)
    };
    let min = if short.is_ascii() { 3 } else { 2 };
    if short.chars().count() < min {
        return false;
    }
    let (ta, tb) = (tokens(a), tokens(b));
    ta.is_subset(&tb) || tb.is_subset(&ta) || long.contains(short.as_str())
}

fn overlap(a: &str, b: &str) -> f64 {
    let (ta, tb) = (tokens(a), tokens(b));
    let both = ta.intersection(&tb).count() as f64;
    let all = ta.union(&tb).count().max(1) as f64;
    let (na, nb) = (
        norm(a).chars().count() as f64,
        norm(b).chars().count() as f64,
    );
    both / all + na.min(nb) / na.max(nb).max(1.0) / 10.0
}

/// 계산으로 거르는 선: 자기 자신을 가리키는 것과, 서로를 포함한다고 하는 쌍(어느 쪽이 큰지 알 수 없어 둘 다).
pub(crate) fn prune(edges: &[(String, String)]) -> Vec<(String, String)> {
    let all: HashSet<(&str, &str)> = edges
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let mut out: Vec<(String, String)> = Vec::new();
    for (a, b) in edges {
        let kept = (a.clone(), b.clone());
        if a != b && !all.contains(&(b.as_str(), a.as_str())) && !out.contains(&kept) {
            out.push(kept);
        }
    }
    out
}

/// 사전에서 이름을 찾은 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Known {
    Is(usize),
    /// 같은 이름이 함께 될 수 없는 종류(TBox `disjoint_pairs`)에 있다. 새 엔티티로 만들지 않는다.
    Blocked,
    No,
}

#[derive(Debug, Clone, Default)]
pub struct Dictionary {
    pub entities: Vec<Entity>,
}

fn str_list(m: &Mapping, key: &str) -> Vec<String> {
    fm::get(m, key)
        .and_then(|v| v.as_sequence())
        .into_iter()
        .flatten()
        .filter_map(fm::scalar_str)
        .collect()
}

fn parse(vault_root: &Path, vault: &str, rel: &str) -> Option<(Entity, bool)> {
    let text = std::fs::read_to_string(vault_root.join(vault).join(rel)).ok()?;
    let m = fm::split(&text).0.map()?.clone();
    let gone = |k: &str| fm::get_str(&m, k).as_deref() == Some("deprecated");
    let part_of = fm::get(&m, "relations")
        .and_then(|v| v.as_sequence())
        .into_iter()
        .flatten()
        .filter_map(|r| r.as_mapping())
        .filter(|r| fm::get_str(r, "rel").as_deref() == Some(PART_OF))
        .filter_map(|r| fm::get_str(r, "to"))
        .collect();
    let e = Entity {
        urn: fm::get_str(&m, "urn_id")?,
        typ: fm::get_str(&m, "type")?,
        title: fm::get_str(&m, "title").filter(|t| !t.trim().is_empty())?,
        aliases: str_list(&m, "aliases"),
        description: fm::get_str(&m, "description"),
        vault: vault.to_string(),
        path: Some(format!("{vault}/{rel}")),
        home: None,
        part_of,
        distinct_from: str_list(&m, "distinct_from"),
    };
    Some((e, gone("status") || gone("rank")))
}

fn read(vault_root: &Path, vault: &str, rel: &str, tbox: &TBox) -> Option<Entity> {
    parse(vault_root, vault, rel)
        .filter(|(e, gone)| !gone && is_type(tbox, &e.typ))
        .map(|(e, _)| e)
}

fn is_entity_file(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    match parts.as_slice() {
        ["knowledge", FOLDER, file] => !["index.md", "log.md"].contains(file),
        ["knowledge", _, file] => file.starts_with("project-"),
        ["user", _, "profile.md"] => true,
        _ => false,
    }
}

impl Dictionary {
    /// `vaults` 의 엔티티 파일을 읽는다: `knowledge/entities/` · 프로젝트 문서 · 사람 프로필.
    pub fn load(vault_root: &Path, vaults: &[String], tbox: &TBox) -> Self {
        let mut entities: Vec<Entity> = Vec::new();
        for v in vaults {
            let dir = vault_root.join(v);
            for bundle in ["knowledge", "user"] {
                for rel in okf::bundle_md_files(&dir, bundle) {
                    if let Some(e) = Some(&rel)
                        .filter(|r| is_entity_file(r))
                        .and_then(|r| read(vault_root, v, r, tbox))
                        && !entities.iter().any(|o| o.urn == e.urn)
                    {
                        entities.push(e);
                    }
                }
            }
        }
        let mut d = Self { entities };
        d.prune_parts();
        d
    }

    /// 파일이 없는 사람(수집 자료에서 본 사람)을 더한다. 이미 있는 urn 은 이름만 보탠다.
    pub fn with_people(mut self, people: Vec<Entity>) -> Self {
        for p in people {
            match self.entities.iter_mut().find(|e| e.urn == p.urn) {
                Some(e) => {
                    for n in p.names() {
                        if !e.names().any(|have| norm(have) == norm(n)) {
                            e.aliases.push(n.to_string());
                        }
                    }
                }
                None => self.entities.push(p),
            }
        }
        self
    }

    fn prune_parts(&mut self) {
        let edges: Vec<(String, String)> = self
            .entities
            .iter()
            .flat_map(|e| e.part_of.iter().map(|p| (e.urn.clone(), p.clone())))
            .collect();
        let kept = prune(&edges);
        for e in &mut self.entities {
            e.part_of
                .retain(|p| kept.contains(&(e.urn.clone(), p.clone())));
        }
    }

    pub(crate) fn at(&self, urn: &str) -> Option<usize> {
        self.entities.iter().position(|e| e.urn == urn)
    }

    /// 이름(제목이나 별칭)이 가리키는 엔티티. 같은 종류를 먼저 찾는다.
    pub fn find(&self, tbox: &TBox, typ: &str, name: &str) -> Option<&Entity> {
        match self.known(tbox, typ, name) {
            Known::Is(i) => Some(&self.entities[i]),
            _ => None,
        }
    }

    pub(crate) fn known(&self, tbox: &TBox, typ: &str, name: &str) -> Known {
        let want = norm(name);
        let same_name: Vec<usize> = (0..self.entities.len())
            .filter(|&i| self.entities[i].names().any(|n| norm(n) == want))
            .collect();
        let pick =
            |f: &dyn Fn(&Entity) -> bool| same_name.iter().copied().find(|&i| f(&self.entities[i]));
        if let Some(i) =
            pick(&|e| e.typ == typ).or_else(|| pick(&|e| !tbox.is_disjoint(&e.typ, typ)))
        {
            return Known::Is(i);
        }
        if same_name.is_empty() {
            Known::No
        } else {
            Known::Blocked
        }
    }

    /// 같은 종류에서 이름 낱말이 포함 관계인 것. 가까운 순.
    pub(crate) fn contained(&self, typ: &str, name: &str) -> Vec<usize> {
        let mut hits: Vec<(usize, f64)> = (0..self.entities.len())
            .filter(|&i| self.entities[i].typ == typ)
            .filter_map(|i| {
                self.entities[i]
                    .names()
                    .filter(|n| name_contains(n, name))
                    .map(|n| overlap(n, name))
                    .fold(None, |best: Option<f64>, s| {
                        Some(best.map_or(s, |b| b.max(s)))
                    })
                    .map(|s| (i, s))
            })
            .collect();
        hits.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        hits.into_iter().map(|(i, _)| i).collect()
    }

    /// `typ` 종류 엔티티의 urn 과 이름들 (뜻이 가까운 것을 찾을 때 견줄 대상).
    pub(crate) fn names_of(&self, typ: &str) -> Vec<(String, Vec<String>)> {
        self.entities
            .iter()
            .filter(|e| e.typ == typ)
            .map(|e| (e.urn.clone(), e.names().map(str::to_string).collect()))
            .collect()
    }

    /// 추출 프롬프트에 보여 줄 사전 (b08 4단계 grounding). 글에 이름이 나온 엔티티를 먼저 싣는다.
    /// 사람은 명부로 따로 보여 주므로 뺀다.
    pub fn shown(&self, texts: &[&str], max: usize) -> Shown {
        let hay: Vec<String> = texts.iter().map(|t| norm(t)).collect();
        let named = |e: &Entity| {
            e.names()
                .map(norm)
                .any(|n| n.chars().count() >= 2 && hay.iter().any(|h| h.contains(&n)))
        };
        let mut picked: Vec<&Entity> = self.entities.iter().filter(|e| e.typ != "person").collect();
        picked.sort_by_key(|e| !named(e));
        picked.truncate(max);
        Shown(
            picked
                .into_iter()
                .map(|e| (e.typ.clone(), e.title.clone(), e.aliases.clone()))
                .collect(),
        )
    }
}

/// 모델에게 보여 준 사전. 모델은 그 안의 것을 `id`(`e<n>`)로 고른다.
#[derive(Debug, Clone, Default)]
pub struct Shown(Vec<(String, String, Vec<String>)>);

impl Shown {
    pub fn json(&self) -> Vec<Value> {
        self.0
            .iter()
            .enumerate()
            .map(|(i, (typ, name, aliases))| json!({"id": format!("e{i}"), "type": typ, "name": name, "aliases": aliases}))
            .collect()
    }

    /// `id` 없이 `[{type, name, aliases}]`. 받는 쪽이 제 차례대로 id 를 붙인다.
    pub fn named(&self) -> Vec<Value> {
        self.0
            .iter()
            .map(|(typ, name, aliases)| json!({"type": typ, "name": name, "aliases": aliases}))
            .collect()
    }

    /// 모델이 고른 `id` 의 (종류, 이름).
    pub fn pick(&self, id: &str) -> Option<(&str, &str)> {
        let (typ, name, _) = self
            .0
            .get(id.trim().strip_prefix('e')?.parse::<usize>().ok()?)?;
        Some((typ, name))
    }
}

fn ys(s: &str) -> serde_yaml::Value {
    serde_yaml::Value::String(s.into())
}

fn put_strs(m: &mut Mapping, key: &str, v: &[String]) {
    if v.is_empty() {
        m.remove(ys(key));
    } else {
        m.insert(
            ys(key),
            serde_yaml::Value::Sequence(v.iter().map(|s| ys(s)).collect()),
        );
    }
}

fn free_rel(vault_root: &Path, vault: &str, typ: &str, name: &str, urn: &str) -> String {
    let slug = write::slugify(name);
    let base = if slug.is_empty() {
        format!("{typ}-{}", &urn[urn.len() - 8..])
    } else {
        format!("{typ}-{slug}")
    };
    let mut k = 1;
    loop {
        let rel = if k == 1 {
            format!("knowledge/{FOLDER}/{base}.md")
        } else {
            format!("knowledge/{FOLDER}/{base}-{k}.md")
        };
        let taken = std::fs::read_to_string(vault_root.join(vault).join(&rel))
            .ok()
            .is_some_and(|t| !t.contains(urn));
        if !taken {
            return rel;
        }
        k += 1;
    }
}

/// 아직 파일이 없는 새 엔티티. urn 은 처음 불린 이름에서 한 번 정해지고 바뀌지 않는다.
/// 지식이 이 엔티티를 가리키게 될 때 [`materialize`] 가 파일을 만든다: 어느 지식도 고르지 않은 이름은 엔티티가 되지 않는다.
pub(crate) fn draft(vault: &str, typ: &str, name: &str, what: Option<&str>) -> Entity {
    let project = typ == "project";
    let slug = write::slugify(name);
    Entity {
        urn: if project {
            urn_id("project", name)
        } else {
            urn_id(typ, &norm(name))
        },
        typ: typ.into(),
        title: name.into(),
        aliases: Vec::new(),
        description: what
            .map(|w| clip_line(w, DESCRIPTION_MAX))
            .filter(|w| !w.is_empty()),
        vault: vault.into(),
        path: None,
        home: (project && !slug.is_empty()).then(|| {
            (
                format!("knowledge/{slug}/project-{slug}.md"),
                format!("project-{slug}"),
            )
        }),
        part_of: Vec::new(),
        distinct_from: Vec::new(),
    }
}

/// 새 엔티티를 바로 파일로 만든다.
#[cfg(test)]
pub(crate) fn create(
    vault_root: &Path,
    vault: &str,
    typ: &str,
    name: &str,
    what: Option<&str>,
) -> AppResult<Entity> {
    let mut e = draft(vault, typ, name, what);
    materialize(vault_root, vault, &mut e)?;
    Ok(e)
}

/// 파일이 없는 엔티티(새 엔티티 · 설정의 사람과 프로젝트 · 수집 자료에서 본 사람)의 파일을 만든다. 만들었으면 `true`.
/// 같은 urn 의 파일이 이미 있으면 그 파일의 것을 따른다.
pub(crate) fn materialize(vault_root: &Path, vault: &str, e: &mut Entity) -> AppResult<bool> {
    if e.path.is_some() {
        return Ok(false);
    }
    let (rel, id) = e.home.clone().unwrap_or_else(|| {
        let rel = free_rel(vault_root, vault, &e.typ, &e.title, &e.urn);
        let stem = rel
            .rsplit('/')
            .next()
            .unwrap_or(&rel)
            .trim_end_matches(".md");
        (rel.clone(), stem.to_string())
    });
    if let Some((found, _)) = parse(vault_root, vault, &rel).filter(|(f, _)| f.urn == e.urn) {
        *e = found;
        return Ok(false);
    }
    let list = |v: &[String]| (!v.is_empty()).then(|| v.to_vec());
    let parts: Vec<Value> = e
        .part_of
        .iter()
        .map(|p| json!({"rel": PART_OF, "to": p}))
        .collect();
    let front = json!({
        "type": e.typ, "id": id, "urn_id": e.urn, "title": e.title, "aliases": list(&e.aliases),
        "description": e.description, "status": "stable",
        "relations": (!parts.is_empty()).then_some(parts), "distinct_from": list(&e.distinct_from),
        "generated": {"by": tting_task_manager_vault::generated_by(), "at": tting_task_manager_vault::now_kst()},
    });
    let body = format!(
        "# {}\n{}",
        e.title,
        e.description
            .as_deref()
            .map(|d| format!("\n{d}\n"))
            .unwrap_or_default()
    );
    write::upsert_json(vault_root, vault, &rel, &front, &body)?;
    e.vault = vault.to_string();
    e.path = Some(format!("{vault}/{rel}"));
    Ok(true)
}

fn edit(vault_root: &Path, e: &Entity, f: impl FnOnce(&mut Mapping)) -> AppResult<()> {
    let path = e
        .path
        .as_deref()
        .ok_or_else(|| AppError::invalid(format!("entity {} has no file", e.urn)))?;
    write::edit_frontmatter(vault_root, path, f)
}

/// 같은 것의 다른 이름을 별칭으로 모은다. 더한 것이 있으면 `true`.
pub(crate) fn add_names(vault_root: &Path, e: &mut Entity, names: &[String]) -> AppResult<bool> {
    let mut added = false;
    for n in names {
        if e.aliases.len() < ALIASES_MAX && !e.names().any(|have| norm(have) == norm(n)) {
            e.aliases.push(n.clone());
            added = true;
        }
    }
    if added && e.path.is_some() {
        let aliases = e.aliases.clone();
        edit(vault_root, e, |m| put_strs(m, "aliases", &aliases))?;
    }
    Ok(added)
}

fn relation_rows(m: &Mapping) -> Vec<serde_yaml::Value> {
    fm::get(m, "relations")
        .and_then(|v| v.as_sequence())
        .cloned()
        .unwrap_or_default()
}

fn is_rel(row: &serde_yaml::Value, rel: &str, to: &str) -> bool {
    row.as_mapping().is_some_and(|r| {
        fm::get_str(r, "rel").as_deref() == Some(rel) && fm::get_str(r, "to").as_deref() == Some(to)
    })
}

fn set_relation(vault_root: &Path, e: &Entity, rel: &str, to: &str, on: bool) -> AppResult<()> {
    edit(vault_root, e, |m| {
        let mut rows = relation_rows(m);
        rows.retain(|r| !is_rel(r, rel, to));
        if on {
            let mut row = Mapping::new();
            row.insert(ys("rel"), ys(rel));
            row.insert(ys("to"), ys(to));
            rows.push(serde_yaml::Value::Mapping(row));
        }
        if rows.is_empty() {
            m.remove(ys("relations"));
        } else {
            m.insert(ys("relations"), serde_yaml::Value::Sequence(rows));
        }
    })
}

impl Dictionary {
    /// `child` 가 `parent` 의 한 부분이라고 적는다. 반대쪽이 이미 적혀 있으면 둘 다 지운다(서로 포함할 수는 없다).
    /// 아직 파일이 없는 엔티티는 기억만 해 두고, 파일을 만들 때 함께 쓴다.
    pub(crate) fn set_part_of(
        &mut self,
        vault_root: &Path,
        child: usize,
        parent: usize,
    ) -> AppResult<bool> {
        let (c_urn, p_urn) = (
            self.entities[child].urn.clone(),
            self.entities[parent].urn.clone(),
        );
        if c_urn == p_urn || self.entities[child].part_of.contains(&p_urn) {
            return Ok(false);
        }
        if self.entities[parent].part_of.contains(&c_urn) {
            self.entities[parent].part_of.retain(|u| u != &c_urn);
            if self.entities[parent].path.is_some() {
                set_relation(vault_root, &self.entities[parent], PART_OF, &c_urn, false)?;
            }
            return Ok(false);
        }
        self.entities[child].part_of.push(p_urn.clone());
        if self.entities[child].path.is_some() {
            set_relation(vault_root, &self.entities[child], PART_OF, &p_urn, true)?;
        }
        Ok(true)
    }

    /// 견줘 보고 다른 것으로 가른 쌍. 다시 묻지 않게 한쪽 파일에 적어 둔다.
    pub(crate) fn set_distinct(&mut self, vault_root: &Path, a: usize, b: usize) -> AppResult<()> {
        let other = self.entities[b].urn.clone();
        let e = &mut self.entities[a];
        if e.distinct_from.contains(&other) {
            return Ok(());
        }
        e.distinct_from.push(other);
        if e.path.is_none() {
            return Ok(());
        }
        let list = e.distinct_from.clone();
        edit(vault_root, e, |m| put_strs(m, "distinct_from", &list))
    }

    pub(crate) fn judged_distinct(&self, a: usize, b: usize) -> bool {
        let (x, y) = (&self.entities[a], &self.entities[b]);
        x.distinct_from.contains(&y.urn) || y.distinct_from.contains(&x.urn)
    }

    /// `urn` 을 가리키는 파일 수 (자기 파일은 뺀다). 합칠 때 더 많이 쓰인 쪽을 남긴다.
    pub(crate) fn refs(&self, vault_root: &Path, vaults: &[String], at: usize) -> usize {
        let e = &self.entities[at];
        let mut n = 0;
        for v in vaults {
            for bundle in ["knowledge", "user"] {
                for rel in okf::bundle_md_files(&vault_root.join(v), bundle) {
                    let path = format!("{v}/{rel}");
                    let has = std::fs::read_to_string(vault_root.join(&path))
                        .is_ok_and(|t| t.contains(&e.urn));
                    n += usize::from(has && Some(&path) != e.path.as_ref());
                }
            }
        }
        n
    }

    /// `loser` 를 `winner` 에 합친다: 이름은 별칭으로 옮기고, 지식이 가리키던 urn 은 `winner` 로 바꾸고,
    /// `loser` 파일은 지우지 않고 지난 것으로 내려 `duplicate_of` 로 잇는다. 고친 지식 파일 수.
    pub(crate) fn merge(
        &mut self,
        vault_root: &Path,
        vaults: &[String],
        winner: usize,
        loser: usize,
    ) -> AppResult<usize> {
        let (w, l) = (self.entities[winner].clone(), self.entities[loser].clone());
        if w.urn == l.urn || w.typ != l.typ {
            return Ok(0);
        }
        let names: Vec<String> = l.names().map(str::to_string).collect();
        add_names(vault_root, &mut self.entities[winner], &names)?;
        if let (None, Some(d)) = (&w.description, &l.description) {
            self.entities[winner].description = Some(d.clone());
            edit(vault_root, &self.entities[winner], |m| {
                m.insert(ys("description"), ys(d));
            })?;
        }
        let mut touched = 0;
        let mut bundles: BTreeSet<(String, &str)> = BTreeSet::new();
        for v in vaults {
            for bundle in ["knowledge", "user"] {
                for rel in okf::bundle_md_files(&vault_root.join(v), bundle) {
                    let path = format!("{v}/{rel}");
                    if Some(&path) == l.path.as_ref() || Some(&path) == w.path.as_ref() {
                        continue;
                    }
                    let p = vault_root.join(&path);
                    let Ok(text) = std::fs::read_to_string(&p) else {
                        continue;
                    };
                    if text.contains(&l.urn) {
                        std::fs::write(&p, text.replace(&l.urn, &w.urn))
                            .map_err(AppError::internal)?;
                        touched += 1;
                        bundles.insert((v.clone(), bundle));
                    }
                }
            }
        }
        if let Some(path) = &l.path {
            set_relation(vault_root, &l, DUPLICATE_OF, &w.urn, true)?;
            write::deprecate(vault_root, path)?;
        }
        for (v, b) in bundles {
            okf::write_indexes(&vault_root.join(v), b).map_err(AppError::internal)?;
        }
        for e in &mut self.entities {
            for u in e.part_of.iter_mut().chain(e.distinct_from.iter_mut()) {
                if *u == l.urn {
                    *u = w.urn.clone();
                }
            }
        }
        self.entities.remove(loser);
        self.prune_parts();
        Ok(touched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ontology::repo_tbox;

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.to_string(), b.to_string())
    }

    #[test]
    fn names_are_cleaned_and_compared_by_words() {
        assert_eq!(
            clean_name("  `Report   exporter` ").as_deref(),
            Some("Report exporter")
        );
        for bad in [
            "",
            "ADS-412",
            "#T1001",
            "https://acme.example/a",
            "12345",
            "--",
        ] {
            assert_eq!(clean_name(bad), None, "{bad}");
        }
        assert_eq!(norm("Report-Exporter v2"), "reportexporterv2");
        assert!(name_contains("billing", "ads-billing"));
        assert!(name_contains("정산", "정산시스템"));
        assert!(name_contains("Report exporter", "exporter report daily"));
        assert!(
            !name_contains("ai", "mail"),
            "짧은 글자 조각은 포함으로 보지 않는다"
        );
        assert!(!name_contains("ads-billing", "report exporter"));
    }

    #[test]
    fn self_loops_and_mutual_containment_are_pruned() {
        let edges = vec![
            pair("a", "a"),
            pair("a", "b"),
            pair("b", "a"),
            pair("c", "a"),
            pair("c", "a"),
            pair("d", "c"),
        ];
        assert_eq!(prune(&edges), vec![pair("c", "a"), pair("d", "c")]);
    }

    #[test]
    fn entity_files_are_the_dictionary() {
        let (d, t) = (tempfile::tempdir().unwrap(), repo_tbox());
        let root = d.path();
        let vaults = vec!["work".to_string()];
        let exporter = create(
            root,
            "work",
            "system",
            "Report exporter",
            Some("Exports the daily report"),
        )
        .unwrap();
        let project = create(root, "work", "project", "ads-billing", None).unwrap();
        assert_eq!(
            exporter.path.as_deref(),
            Some("work/knowledge/entities/system-report-exporter.md")
        );
        assert_eq!(
            project.path.as_deref(),
            Some("work/knowledge/ads-billing/project-ads-billing.md")
        );
        assert_eq!(
            create(root, "work", "system", "report-exporter", None)
                .unwrap()
                .urn,
            exporter.urn,
            "같은 이름은 같은 urn 이다"
        );
        std::fs::create_dir_all(root.join("work/user/dana")).unwrap();
        std::fs::write(
            root.join("work/user/dana/profile.md"),
            "---\ntype: person\nid: person-dana\nurn_id: unv:person:0123456789ab\ntitle: Dana Kim\n---\n\n# Dana Kim\n",
        )
        .unwrap();

        let mut dict = Dictionary::load(root, &vaults, &t);
        assert_eq!(dict.entities.len(), 3);
        let at = dict.at(&exporter.urn).unwrap();
        assert!(
            add_names(
                root,
                &mut dict.entities[at],
                &["리포트 내보내기".into(), "REPORT EXPORTER".into()]
            )
            .unwrap()
        );
        let dict = Dictionary::load(root, &vaults, &t);
        let at = dict.at(&exporter.urn).unwrap();
        assert_eq!(dict.entities[at].aliases, vec!["리포트 내보내기"]);
        assert_eq!(dict.known(&t, "system", "리포트 내보내기"), Known::Is(at));
        assert_eq!(
            dict.known(&t, "system", "ADS billing"),
            Known::Is(dict.at(&project.urn).unwrap()),
            "같은 이름이 함께 될 수 있는 종류에 있으면 그것이다"
        );
        assert_eq!(
            dict.known(&t, "system", "Dana Kim"),
            Known::Blocked,
            "사람과 시스템은 같은 것이 될 수 없다"
        );
        assert_eq!(dict.known(&t, "system", "Invoice store"), Known::No);
        assert_eq!(dict.contained("system", "exporter"), vec![at]);
        assert!(
            dict.contained("dataset", "exporter").is_empty(),
            "같은 종류 안에서만 견준다"
        );
        let shown = dict.shown(&["어제 ads-billing 배포"], 10);
        assert_eq!(
            shown.json()[0]["name"],
            "ads-billing",
            "글에 나온 것이 먼저다"
        );
        assert_eq!(shown.json().len(), 2);
        assert_eq!(shown.pick("e1"), Some(("system", "Report exporter")));
        assert_eq!(shown.pick("e9"), None);
    }

    #[test]
    fn merging_moves_names_and_links_and_keeps_the_old_file() {
        let (d, t) = (tempfile::tempdir().unwrap(), repo_tbox());
        let root = d.path();
        let vaults = vec!["work".to_string()];
        let a = create(root, "work", "system", "Report exporter", None).unwrap();
        let b = create(
            root,
            "work",
            "system",
            "리포트 내보내기",
            Some("일일 리포트를 내보낸다"),
        )
        .unwrap();
        let c = create(root, "work", "system", "Exporter queue", None).unwrap();
        std::fs::create_dir_all(root.join("work/knowledge/ads-billing")).unwrap();
        let rule = format!(
            "---\ntype: rule\nid: rule-a\nurn_id: unv:rule:0123456789ab\ntitle: 내보내기 시각\nrelations:\n- rel: about\n  to: {}\n---\n\n09:00 에 내보낸다.\n",
            b.urn
        );
        std::fs::write(root.join("work/knowledge/ads-billing/rule-a.md"), &rule).unwrap();

        let mut dict = Dictionary::load(root, &vaults, &t);
        let (ia, ib, ic) = (
            dict.at(&a.urn).unwrap(),
            dict.at(&b.urn).unwrap(),
            dict.at(&c.urn).unwrap(),
        );
        assert!(dict.set_part_of(root, ic, ib).unwrap());
        assert!(
            !dict.set_part_of(root, ib, ic).unwrap(),
            "서로 포함한다고 하면 둘 다 지운다"
        );
        assert!(dict.entities[ic].part_of.is_empty() && dict.entities[ib].part_of.is_empty());
        assert!(dict.set_part_of(root, ic, ib).unwrap());
        dict.set_distinct(root, ic, ia).unwrap();
        assert!(dict.judged_distinct(ia, ic));

        assert_eq!(dict.merge(root, &vaults, ia, ib).unwrap(), 2);
        let after =
            std::fs::read_to_string(root.join("work/knowledge/ads-billing/rule-a.md")).unwrap();
        assert_eq!(
            after,
            rule.replace(&b.urn, &a.urn),
            "가리키는 urn 만 바뀐다"
        );
        let old = std::fs::read_to_string(root.join(b.path.as_deref().unwrap())).unwrap();
        assert!(
            old.contains("status: deprecated") && old.contains("rel: duplicate_of"),
            "{old}"
        );

        let dict = Dictionary::load(root, &vaults, &t);
        assert_eq!(dict.entities.len(), 2);
        let w = &dict.entities[dict.at(&a.urn).unwrap()];
        assert_eq!(w.aliases, vec!["리포트 내보내기"]);
        assert_eq!(w.description.as_deref(), Some("일일 리포트를 내보낸다"));
        assert_eq!(
            dict.entities[dict.at(&c.urn).unwrap()].part_of,
            vec![a.urn.clone()]
        );
    }
}
