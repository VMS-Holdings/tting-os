//! TBox (`ontology/memory-schema.yaml`) — 검증 게이트 · 경량 추론기 · 추출 프롬프트 스키마.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use chrono::{DateTime, Duration, Utc};
use regex::Regex;
use serde::Serialize;
use serde_yaml::Value;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_skills::{Skills, slots};

/// `same_work_as` 연결 요소 폐포 상한.
const CLOSURE_MAX_NODES: usize = 20;
/// temporal_inversion 허용 오차.
const INVERSION_SLACK_MINUTES: i64 = 5;

#[derive(Debug, Clone, Default)]
pub struct ClassDef {
    pub parent: Option<String>,
    pub permanent: bool,
    /// 거짓이면 아직 정해지지 않은 것을 말한다 (제안 · 목표 · 요청).
    pub settled: bool,
    /// 참이면 정해진 말이 나와도 닫히지 않는다 (목표는 바뀔 때까지 남는다).
    pub standing: bool,
    pub description: String,
}

#[derive(Debug, Clone, Default)]
pub struct RelDef {
    pub symmetric: bool,
    pub transitive: bool,
    pub inverse: Option<String>,
    pub domain: Vec<String>,
    pub range: Vec<String>,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct TBox {
    pub version: String,
    pub urn_re: Regex,
    pub fact_key_re: Regex,
    /// 선언 순서 유지.
    pub class_order: Vec<String>,
    pub classes: BTreeMap<String, ClassDef>,
    pub disjoint: Vec<(String, String)>,
    pub rel_order: Vec<String>,
    pub relations: BTreeMap<String, RelDef>,
    pub exclusion_rules: Vec<String>,
    pub precedence: Vec<String>,
}

fn yaml_str(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_string()
}

fn list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_sequence)
        .map(|s| {
            s.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

impl TBox {
    pub fn load(path: &Path) -> AppResult<Self> {
        let text = std::fs::read_to_string(path).map_err(|e| {
            AppError::unavailable(format!("could not read TBox {}: {e}", path.display()))
        })?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> AppResult<Self> {
        let v: Value =
            serde_yaml::from_str(text).map_err(|e| AppError::invalid(format!("TBox YAML: {e}")))?;
        let ids = v.get("identifiers");
        let re = |k: &str, d: &str| -> AppResult<Regex> {
            let p = ids
                .and_then(|i| i.get(k))
                .and_then(Value::as_str)
                .unwrap_or(d);
            Regex::new(p).map_err(|e| AppError::invalid(format!("TBox {k} regex: {e}")))
        };
        let mut classes = BTreeMap::new();
        let mut class_order = Vec::new();
        for (k, c) in v
            .get("classes")
            .and_then(Value::as_mapping)
            .into_iter()
            .flatten()
        {
            let name = k.as_str().unwrap_or_default().to_string();
            class_order.push(name.clone());
            classes.insert(
                name,
                ClassDef {
                    parent: c.get("parent").and_then(Value::as_str).map(str::to_string),
                    permanent: c.get("permanent").and_then(Value::as_bool).unwrap_or(true),
                    settled: c.get("settled").and_then(Value::as_bool).unwrap_or(true),
                    standing: c.get("standing").and_then(Value::as_bool).unwrap_or(false),
                    description: yaml_str(c.get("description")),
                },
            );
        }
        let mut relations = BTreeMap::new();
        let mut rel_order = Vec::new();
        for (k, r) in v
            .get("relations")
            .and_then(Value::as_mapping)
            .into_iter()
            .flatten()
        {
            let name = k.as_str().unwrap_or_default().to_string();
            rel_order.push(name.clone());
            relations.insert(
                name,
                RelDef {
                    symmetric: r.get("symmetric").and_then(Value::as_bool).unwrap_or(false),
                    transitive: r
                        .get("transitive")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    inverse: r.get("inverse").and_then(Value::as_str).map(str::to_string),
                    domain: list(r.get("domain")),
                    range: list(r.get("range")),
                    description: yaml_str(r.get("description")),
                },
            );
        }
        let disjoint = v
            .get("disjoint_pairs")
            .and_then(Value::as_sequence)
            .map(|s| {
                s.iter()
                    .filter_map(|p| {
                        let l = p.as_sequence()?;
                        Some((
                            l.first()?.as_str()?.to_string(),
                            l.get(1)?.as_str()?.to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let tb = Self {
            version: v
                .get("version")
                .and_then(|x| {
                    x.as_str()
                        .map(str::to_string)
                        .or_else(|| x.as_f64().map(|f| f.to_string()))
                })
                .unwrap_or_default(),
            urn_re: re("urn_id", r"^unv:[a-z][a-z0-9_-]*:[a-z0-9][a-z0-9._-]*$")?,
            fact_key_re: re("fact_key", r"^[a-z0-9][a-z0-9._-]*:[a-z0-9][a-z0-9._/-]*$")?,
            class_order,
            classes,
            disjoint,
            rel_order,
            relations,
            exclusion_rules: list(v.get("exclusion_rules")),
            precedence: list(v.get("precedence")),
        };
        for (n, c) in &tb.classes {
            if let Some(p) = &c.parent
                && !tb.classes.contains_key(p)
            {
                return Err(AppError::invalid(format!(
                    "TBox: parent {p} of {n} not found"
                )));
            }
        }
        Ok(tb)
    }

    pub fn is_class(&self, c: &str) -> bool {
        self.classes.contains_key(c)
    }

    /// 자신 포함 조상 (가까운 순).
    pub fn lineage(&self, c: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = Some(c.to_string());
        while let Some(x) = cur {
            if out.contains(&x) {
                break;
            }
            cur = self.classes.get(&x).and_then(|d| d.parent.clone());
            out.push(x);
        }
        out
    }

    pub fn is_a(&self, c: &str, target: &str) -> bool {
        self.lineage(c).iter().any(|x| x == target)
    }

    /// 비어 있으면 제한 없음.
    fn satisfies(&self, c: &str, allowed: &[String]) -> bool {
        allowed.is_empty() || allowed.iter().any(|a| self.is_a(c, a))
    }

    pub fn is_disjoint(&self, a: &str, b: &str) -> bool {
        let la = self.lineage(a);
        let lb = self.lineage(b);
        self.disjoint
            .iter()
            .any(|(x, y)| (la.contains(x) && lb.contains(y)) || (la.contains(y) && lb.contains(x)))
    }

    pub fn is_claim(&self, c: &str) -> bool {
        self.is_a(c, "claim")
    }

    /// 아직 정해지지 않은 것을 말하는 종류인가 (제안 · 목표 · 요청).
    pub fn is_unsettled(&self, c: &str) -> bool {
        self.classes.get(c).is_some_and(|d| !d.settled)
    }

    /// 두 진술을 서로 견줄 수 있는가: 정해진 것끼리, 또는 같은 종류의 정해지지 않은 것끼리.
    /// 제안이 결정을 대체하거나, 목표가 지금 값과 충돌하는 일이 없게 한다.
    pub fn comparable(&self, a: &str, b: &str) -> bool {
        match (self.is_unsettled(a), self.is_unsettled(b)) {
            (false, false) => true,
            (true, true) => a == b,
            _ => false,
        }
    }

    /// 정해진 말 `new` 가 나오면 같은 대상의 앞선 `old` 가 닫히는가: 제안 · 요청은 답을 얻은 것이라 닫히고, 목표는 남는다.
    pub fn answers(&self, new: &str, old: &str) -> bool {
        self.is_claim(new)
            && !self.is_unsettled(new)
            && self
                .classes
                .get(old)
                .is_some_and(|d| !d.settled && !d.standing)
    }

    pub fn is_episode(&self, c: &str) -> bool {
        self.is_a(c, "episode")
    }

    pub fn validate(&self, nodes: &[VNode], edges: &[VEdge]) -> Vec<ValidationIssue> {
        let mut out = Vec::new();
        let by_key: HashMap<&str, &VNode> = nodes.iter().map(|n| (n.key.as_str(), n)).collect();
        for n in nodes {
            if n.kind != "concept" {
                continue;
            }
            if let Some(t) = &n.typ
                && !self.is_class(t)
            {
                out.push(issue(
                    &n.key,
                    "unknown_class",
                    Sev::Warn,
                    format!("TBox 에 없는 클래스: {t}"),
                ));
            }
            if let Some(u) = &n.urn_id
                && !self.urn_re.is_match(u)
            {
                out.push(issue(
                    &n.key,
                    "invalid_urn_id",
                    Sev::Error,
                    format!("urn_id 형식 오류: {u}"),
                ));
            }
            if let Some(f) = &n.fact_key
                && !self.fact_key_re.is_match(f)
            {
                out.push(issue(
                    &n.key,
                    "invalid_fact_key",
                    Sev::Warn,
                    format!("fact_key 네임스페이스 오류: {f}"),
                ));
            }
            if let (Some(p), Some(r)) = (n.phenomenon_at, n.result_at) {
                let promise = n.typ.as_deref().is_some_and(|t| self.is_a(t, "promise"));
                if !promise && p > r + Duration::minutes(INVERSION_SLACK_MINUTES) {
                    out.push(issue(
                        &n.key,
                        "temporal_inversion",
                        Sev::Warn,
                        format!("phenomenon_at({p}) 이 result_at({r}) 보다 늦습니다"),
                    ));
                }
            }
        }
        for e in edges {
            let Some(def) = self.relations.get(&e.rel) else {
                out.push(issue(
                    &e.src,
                    "unknown_relation",
                    Sev::Warn,
                    format!("TBox 에 없는 관계: {} → {}", e.rel, e.dst),
                ));
                continue;
            };
            let st = by_key
                .get(e.src.as_str())
                .filter(|n| n.kind == "concept")
                .and_then(|n| n.typ.clone())
                .filter(|t| self.is_class(t));
            let dt = by_key
                .get(e.dst.as_str())
                .filter(|n| n.kind == "concept")
                .and_then(|n| n.typ.clone())
                .filter(|t| self.is_class(t));
            if let Some(t) = &st
                && !self.satisfies(t, &def.domain)
            {
                out.push(issue(
                    &e.src,
                    "domain_mismatch",
                    Sev::Error,
                    format!("{} 의 domain {:?} 에 {t} 가 없습니다", e.rel, def.domain),
                ));
            }
            if let Some(t) = &dt
                && !self.satisfies(t, &def.range)
            {
                out.push(issue(
                    &e.src,
                    "range_mismatch",
                    Sev::Error,
                    format!(
                        "{} 의 range {:?} 에 {t} ({}) 가 없습니다",
                        e.rel, def.range, e.dst
                    ),
                ));
            }
            if matches!(e.rel.as_str(), "same_work_as" | "duplicate_of")
                && let (Some(a), Some(b)) = (&st, &dt)
                && self.is_disjoint(a, b)
            {
                out.push(issue(
                    &e.src,
                    "disjoint_merge",
                    Sev::Error,
                    format!("상호배타 타입 {a} ↔ {b} 를 {} 로 묶었습니다", e.rel),
                ));
            }
        }
        out
    }

    /// 역관계 · 대칭 · 대칭+전이(연결 요소 ≤ 20) 폐포. 명시 간선과 겹치는 것은 빼고 돌려준다.
    pub fn infer(&self, explicit: &[(String, String, String)]) -> Vec<(String, String, String)> {
        let have: BTreeSet<(String, String, String)> = explicit.iter().cloned().collect();
        let mut out: BTreeSet<(String, String, String)> = BTreeSet::new();
        let add = |t: (String, String, String), out: &mut BTreeSet<_>| {
            if t.0 != t.1 && !have.contains(&t) {
                out.insert(t);
            }
        };
        for (s, d, r) in explicit {
            let Some(def) = self.relations.get(r) else {
                continue;
            };
            if let Some(inv) = &def.inverse {
                add((d.clone(), s.clone(), inv.clone()), &mut out);
            }
            if def.symmetric {
                add((d.clone(), s.clone(), r.clone()), &mut out);
            }
        }
        // 대칭+전이 관계: 연결 요소 폐포
        for (rname, def) in &self.relations {
            if !def.transitive {
                continue;
            }
            let pairs: Vec<(&String, &String)> = explicit
                .iter()
                .filter(|(_, _, r)| r == rname)
                .map(|(s, d, _)| (s, d))
                .collect();
            if pairs.is_empty() {
                continue;
            }
            for comp in components(&pairs, def.symmetric) {
                if comp.len() > CLOSURE_MAX_NODES {
                    continue;
                }
                if def.symmetric {
                    for a in &comp {
                        for b in &comp {
                            add((a.clone(), b.clone(), rname.clone()), &mut out);
                        }
                    }
                } else {
                    for (a, b) in directed_closure(&pairs, &comp) {
                        add((a, b, rname.clone()), &mut out);
                    }
                }
            }
        }
        out.into_iter().collect()
    }

    /// 추출 LLM 에 넣는 TypeScript 스키마 + 제외 규칙. 글은 `skill` 의 `## schema` · `## schema.precedence` 에 있다.
    pub fn schema_prompt(&self, skills: &Skills, skill: &str) -> AppResult<String> {
        let union = |names: &[String]| {
            let quoted: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
            quoted.join(" | ")
        };
        let bullets = |rules: &[String]| {
            let lines: Vec<String> = rules.iter().map(|r| format!("- {r}")).collect();
            lines.join("\n")
        };
        let classes: Vec<String> = self
            .class_order
            .iter()
            .map(|c| {
                let d = &self.classes[c];
                let parent = d
                    .parent
                    .as_deref()
                    .map(|p| format!(" (⊂ {p})"))
                    .unwrap_or_default();
                format!("// {c}{parent}: {}", d.description)
            })
            .collect();
        let precedence = if self.precedence.is_empty() {
            None
        } else {
            Some(skills.render(
                skill,
                "schema.precedence",
                &slots! {"rules" => bullets(&self.precedence)},
            )?)
        };
        skills.render(
            skill,
            "schema",
            &slots! {
                "version" => self.version.as_str(),
                "types" => union(&self.class_order),
                "relations" => union(&self.rel_order),
                "fact_key_pattern" => self.fact_key_re.as_str(),
                "classes" => classes.join("\n"),
                "exclusion_rules" => bullets(&self.exclusion_rules),
                "precedence" => precedence,
            },
        )
    }
}

fn components<'a>(pairs: &[(&'a String, &'a String)], undirected: bool) -> Vec<Vec<String>> {
    let mut adj: BTreeMap<&String, BTreeSet<&String>> = BTreeMap::new();
    for (a, b) in pairs {
        adj.entry(a).or_default().insert(b);
        adj.entry(b).or_default();
        if undirected {
            adj.entry(b).or_default().insert(a);
        } else {
            adj.entry(b).or_default().insert(a); // 연결성은 방향 무시로 본다
        }
    }
    let mut seen: BTreeSet<&String> = BTreeSet::new();
    let mut out = Vec::new();
    for start in adj.keys() {
        if seen.contains(start) {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![*start];
        while let Some(x) = stack.pop() {
            if !seen.insert(x) {
                continue;
            }
            comp.push(x.clone());
            for y in &adj[x] {
                if !seen.contains(y) {
                    stack.push(y);
                }
            }
        }
        comp.sort();
        out.push(comp);
    }
    out
}

fn directed_closure(pairs: &[(&String, &String)], comp: &[String]) -> Vec<(String, String)> {
    let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (a, b) in pairs {
        adj.entry(a.as_str()).or_default().push(b.as_str());
    }
    let mut out = Vec::new();
    for a in comp {
        let mut seen = BTreeSet::new();
        let mut stack = vec![a.as_str()];
        while let Some(x) = stack.pop() {
            for y in adj.get(x).into_iter().flatten() {
                if seen.insert(*y) {
                    stack.push(y);
                }
            }
        }
        for b in seen {
            out.push((a.clone(), b.to_string()));
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sev {
    Error,
    Warn,
}

#[derive(Debug, Clone, Serialize)]
pub struct ValidationIssue {
    pub node_key: String,
    pub rule: &'static str,
    pub severity: Sev,
    pub message: String,
}

fn issue(k: &str, rule: &'static str, severity: Sev, message: String) -> ValidationIssue {
    ValidationIssue {
        node_key: k.into(),
        rule,
        severity,
        message,
    }
}

/// 검증용 노드 보기.
#[derive(Debug, Clone, Default)]
pub struct VNode {
    pub key: String,
    pub kind: String,
    pub typ: Option<String>,
    pub urn_id: Option<String>,
    pub fact_key: Option<String>,
    pub phenomenon_at: Option<DateTime<Utc>>,
    pub result_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct VEdge {
    pub src: String,
    pub dst: String,
    pub rel: String,
}

#[cfg(test)]
pub(crate) fn repo_tbox() -> TBox {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../ontology/memory-schema.yaml");
    TBox::load(&p).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn loads_repo_tbox() {
        let t = repo_tbox();
        assert_eq!(t.classes.len(), 23);
        assert_eq!(t.relations.len(), 18);
        assert_eq!(t.disjoint.len(), 5);
        assert!(t.is_a("issue", "episode"));
        assert!(t.is_disjoint("person", "decision"));
        assert!(!t.is_disjoint("decision", "fact"));
        assert!(!t.classes["issue"].permanent && t.classes["fact"].permanent);
        // 제안 · 목표 · 요청은 진술이지만 정해진 것이 아니다
        for c in ["proposal", "goal", "request"] {
            assert!(
                t.is_claim(c) && t.is_unsettled(c) && !t.classes[c].permanent,
                "{c}"
            );
        }
        assert!(!t.is_unsettled("decision") && !t.is_unsettled("promise"));
        assert!(t.comparable("decision", "fact") && t.comparable("goal", "goal"));
        assert!(!t.comparable("proposal", "decision") && !t.comparable("goal", "proposal"));
        // 결정은 앞선 제안 · 요청을 닫고, 목표는 남긴다. 제안은 아무것도 닫지 않는다
        assert!(t.answers("decision", "proposal") && t.answers("fact", "request"));
        assert!(!t.answers("decision", "goal") && !t.answers("proposal", "request"));
        assert!(!t.answers("decision", "fact") && !t.answers("person", "proposal"));
        assert!(t.relations["same_work_as"].symmetric && t.relations["same_work_as"].transitive);
        assert_eq!(
            t.relations["supersedes"].inverse.as_deref(),
            Some("superseded_by")
        );
    }

    #[test]
    fn schema_prompt_is_filled_from_the_bundled_skill() {
        let mut t = repo_tbox();
        let skills = Skills::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills"),
            Path::new("/nonexistent"),
        );
        let id = "knowledge/knowledge-extract";
        let p = t.schema_prompt(&skills, id).unwrap();
        assert!(p.starts_with(
            "// tting-task-manager memory TBox v1.0\ntype StatementType = \"claim\" | "
        ));
        assert!(p.contains("\"work_item\"") && p.contains("type Relation = \""));
        assert!(p.contains("  fact_key?: string;      // key of the target. /^[a-z0-9]"));
        assert!(p.contains("\n// decision (⊂ claim): A decision made by the team\n"));
        assert!(p.contains("(NOT_AN_ENTITY):\n- Progress notices"));
        assert!(p.contains("\n\n[PRECEDENCE]\n- If the same source"));
        assert!(p.find("quote").unwrap() < p.find("reasoning").unwrap());
        assert!(!p.contains("{{"));

        t.precedence.clear();
        let p = t.schema_prompt(&skills, id).unwrap();
        assert!(!p.contains("[PRECEDENCE]") && p.ends_with("are still extracted"));
    }

    #[test]
    fn validation_rules() {
        let t = repo_tbox();
        let ts = |s: &str| Some(s.parse::<DateTime<Utc>>().unwrap());
        let n = |k: &str, ty: &str| VNode {
            key: k.into(),
            kind: "concept".into(),
            typ: Some(ty.into()),
            ..Default::default()
        };
        let nodes = vec![
            VNode {
                urn_id: Some("bad urn".into()),
                fact_key: Some("NoNamespace".into()),
                phenomenon_at: ts("2026-12-10T00:00:00Z"),
                result_at: ts("2026-12-09T00:00:00Z"),
                ..n("a", "decision")
            },
            VNode {
                phenomenon_at: ts("2026-12-10T00:00:00Z"),
                result_at: ts("2026-12-09T00:00:00Z"),
                ..n("p", "promise")
            },
            n("b", "person"),
            n("c", "issue"),
            n("u", "mystery"),
        ];
        let e = |s: &str, d: &str, r: &str| VEdge {
            src: s.into(),
            dst: d.into(),
            rel: r.into(),
        };
        let edges = vec![
            e("a", "c", "supersedes"),
            e("b", "a", "duplicate_of"),
            e("a", "c", "frobs"),
            e("a", "c", "subtask_of"),
        ];
        let iss = t.validate(&nodes, &edges);
        let rules: Vec<&str> = iss.iter().map(|i| i.rule).collect();
        for r in [
            "invalid_urn_id",
            "invalid_fact_key",
            "temporal_inversion",
            "range_mismatch",
            "disjoint_merge",
            "unknown_relation",
            "unknown_class",
            "domain_mismatch",
        ] {
            assert!(rules.contains(&r), "{r} 없음: {rules:?}");
        }
        assert_eq!(
            iss.iter()
                .filter(|i| i.rule == "temporal_inversion")
                .count(),
            1,
            "promise 는 제외"
        );
    }

    #[test]
    fn inverse_and_symmetric() {
        let t = repo_tbox();
        let ex = vec![
            ("a".to_string(), "b".to_string(), "supersedes".to_string()),
            ("x".into(), "y".into(), "related".into()),
        ];
        let inf = t.infer(&ex);
        assert!(inf.contains(&("b".into(), "a".into(), "superseded_by".into())));
        assert!(inf.contains(&("y".into(), "x".into(), "related".into())));
        assert_eq!(inf.len(), 2);
    }

    fn arb_edges() -> impl Strategy<Value = Vec<(String, String, String)>> {
        proptest::collection::vec(
            (
                0u8..30,
                0u8..30,
                prop_oneof![
                    Just("same_work_as"),
                    Just("supersedes"),
                    Just("related"),
                    Just("blocks")
                ],
            ),
            0..60,
        )
        .prop_map(|v| {
            v.into_iter()
                .filter(|(a, b, _)| a != b)
                .map(|(a, b, r)| (format!("n{a}"), format!("n{b}"), r.to_string()))
                .collect()
        })
    }

    proptest! {
        #[test]
        fn inference_is_idempotent(ex in arb_edges()) {
            let t = repo_tbox();
            let inf = t.infer(&ex);
            let mut all: BTreeSet<_> = ex.iter().cloned().collect();
            all.extend(inf.iter().cloned());
            let all_v: Vec<_> = all.iter().cloned().collect();
            let again = t.infer(&all_v);
            prop_assert!(again.is_empty(), "추론 결과에서 다시 추론하면 새 간선이 없어야 한다: {:?}", again);
        }

        #[test]
        fn same_work_as_closure_complete_in_small_components(ex in arb_edges()) {
            let t = repo_tbox();
            let inf = t.infer(&ex);
            let mut all: BTreeSet<_> = ex.iter().cloned().collect();
            all.extend(inf);
            let sw: Vec<(&String, &String)> = ex.iter().filter(|e| e.2 == "same_work_as").map(|e| (&e.0, &e.1)).collect();
            for comp in components(&sw, true) {
                if comp.len() <= CLOSURE_MAX_NODES {
                    for a in &comp { for b in &comp { if a != b {
                        prop_assert!(all.contains(&(a.clone(), b.clone(), "same_work_as".to_string())));
                    }}}
                }
            }
            // 대칭·역관계 성질
            for (a, b, r) in &all {
                match r.as_str() {
                    "related" | "same_work_as" => prop_assert!(all.contains(&(b.clone(), a.clone(), r.clone()))),
                    "supersedes" => prop_assert!(all.contains(&(b.clone(), a.clone(), "superseded_by".to_string()))),
                    _ => {}
                }
            }
            // 자기 고리 없음
            prop_assert!(all.iter().all(|(a, b, _)| a != b));
        }
    }

    #[test]
    fn closure_cap() {
        let t = repo_tbox();
        let ex: Vec<(String, String, String)> = (0..25)
            .map(|i| {
                (
                    format!("n{i}"),
                    format!("n{}", i + 1),
                    "same_work_as".to_string(),
                )
            })
            .collect();
        let inf = t.infer(&ex);
        // 26노드 요소는 폐포하지 않고 대칭만
        assert_eq!(inf.len(), 25);
    }
}
