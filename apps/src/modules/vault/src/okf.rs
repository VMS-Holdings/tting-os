//! OKF v0.2 번들 규격 — 개념 파일·링크·목차(index.md) 생성·`vault check` 룰셋.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::LazyLock;

use chrono::{DateTime, NaiveDate};
use regex::Regex;
use serde::Serialize;
use serde_yaml::{Mapping, Value};

use crate::fm::{self, Front};

/// 기본 OKF 번들 (vault 안 폴더).
const BUNDLES: [&str; 2] = ["knowledge", "user"];
const OKF_VERSION: &str = "0.2";
pub const STATUSES: [&str; 3] = ["draft", "stable", "deprecated"];
const LOG_MAX_LINES: usize = 500;
/// 앱이 만들어 채우는 폴더. 지식의 주제로 고르지 않는다.
const GENERATED_TOPICS: [&str; 1] = ["community"];

static MD_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(!?)\[([^\]]*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)"#).unwrap());
static WIKI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(!?)\[\[[^\]]+\]\]").unwrap());
static INLINE_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`[^`]*`").unwrap());
static BLOCK_SUSPECT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s\^[A-Za-z0-9-]+\s*$").unwrap());
static SCHEME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9+.-]*:").unwrap());
static ISO_TZ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:?\d{2})$").unwrap()
});
static DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2}$").unwrap());
static LOG_HEAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^##\s+(\d{4}-\d{2}-\d{2})").unwrap());
static BY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(ai\.tting/[0-9a-f]{7,40}|[a-z0-9][a-z0-9._-]*/[0-9a-f]{7,40}|claude-code/[A-Za-z0-9._:\[\]-]+|human:[A-Za-z0-9._-]+|process:[A-Za-z0-9._-]+)$").unwrap()
});

/// 일화 문서 `state` 중 끝난 일. 작업 일화를 쓰는 보강과 색인 계층을 정하는 kg 가 같이 본다.
pub const CLOSED_STATES: [&str; 5] = ["done", "canceled", "cancelled", "closed", "merged"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub severity: Severity,
    /// vault 기준 상대 경로.
    pub path: String,
    pub rule: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CheckReport {
    pub vault: String,
    pub ok: bool,
    pub files: usize,
    pub errors: Vec<Issue>,
    pub warnings: Vec<Issue>,
}

/// ISO 8601 + 시간대.
pub fn is_iso_tz(s: &str) -> bool {
    ISO_TZ.is_match(s)
        && (DateTime::parse_from_rfc3339(s).is_ok()
            || DateTime::parse_from_str(s, "%Y-%m-%dT%H:%M%z").is_ok()
            || fix_tz(s).is_some())
}

fn fix_tz(s: &str) -> Option<DateTime<chrono::FixedOffset>> {
    // `+0900` · 초 없는 형태 보정
    let mut t = s.to_string();
    if t.ends_with('Z') {
        t.truncate(t.len() - 1);
        t.push_str("+00:00");
    }
    for f in [
        "%Y-%m-%dT%H:%M:%S%.f%:z",
        "%Y-%m-%dT%H:%M:%S%z",
        "%Y-%m-%dT%H:%M%:z",
        "%Y-%m-%dT%H:%M%z",
    ] {
        if let Ok(d) = DateTime::parse_from_str(&t, f) {
            return Some(d);
        }
    }
    None
}

/// ISO 문자열 → UTC 시각.
pub fn parse_time(s: &str) -> Option<DateTime<chrono::Utc>> {
    if DATE.is_match(s) {
        return NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .ok()
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|t| t.and_utc());
    }
    DateTime::parse_from_rfc3339(s)
        .ok()
        .or_else(|| fix_tz(s))
        .map(|d| d.with_timezone(&chrono::Utc))
}

fn is_date(s: &str) -> bool {
    DATE.is_match(s) && NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

/// 번들 안 `.md` (vault 기준 상대 경로). `.`·`_` 로 시작하는 폴더는 뺀다.
pub fn bundle_md_files(vault_dir: &Path, bundle: &str) -> Vec<String> {
    let root = vault_dir.join(bundle);
    let mut out = Vec::new();
    if !root.is_dir() {
        return out;
    }
    let walker = walkdir::WalkDir::new(&root)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let n = e.file_name().to_string_lossy();
            !(e.file_type().is_dir() && (n.starts_with('.') || n.starts_with('_')))
        });
    for e in walker.flatten() {
        if e.file_type().is_file()
            && e.path().extension().and_then(|s| s.to_str()) == Some("md")
            && let Ok(rel) = e.path().strip_prefix(vault_dir)
        {
            out.push(rel_str(rel));
        }
    }
    out
}

pub fn rel_str(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

pub fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

pub fn parent_dir(rel: &str) -> &str {
    rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

/// 개념 파일 = index.md · log.md 가 아닌 `.md`.
pub fn is_concept(rel: &str) -> bool {
    !matches!(file_name(rel), "index.md" | "log.md")
}

/// vault 의 번들 이름들 (`index.json` categories 의 bundle 필드 + 기본 2개).
pub fn vault_bundles(vault_dir: &Path) -> Vec<String> {
    let mut set: BTreeSet<String> = BTreeSet::new();
    for b in BUNDLES {
        if vault_dir.join(b).is_dir() {
            set.insert(b.to_string());
        }
    }
    if let Ok(t) = std::fs::read_to_string(vault_dir.join("index.json"))
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&t)
    {
        for c in v
            .get("categories")
            .and_then(|c| c.as_array())
            .into_iter()
            .flatten()
        {
            if let (Some(b), Some(p)) = (
                c.get("bundle").and_then(|x| x.as_str()),
                c.get("path").and_then(|x| x.as_str()),
            ) && !b.is_empty()
                && vault_dir.join(p).is_dir()
            {
                set.insert(p.to_string());
            }
        }
    }
    set.into_iter().collect()
}

/// 지식 번들의 주제 폴더와 그 안의 개념 수. 많은 것부터.
pub fn knowledge_topics(vault_dir: &Path) -> Vec<(String, usize)> {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for rel in bundle_md_files(vault_dir, "knowledge") {
        let mut parts = rel.split('/').skip(1);
        if let (Some(topic), Some(_)) = (parts.next(), parts.next())
            && is_concept(&rel)
            && !GENERATED_TOPICS.contains(&topic)
        {
            *count.entry(topic.to_string()).or_default() += 1;
        }
    }
    let mut out: Vec<(String, usize)> = count.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub text: String,
    pub target: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkProblem {
    Wiki(String),
    Embed(String),
    Dataview,
    Root(String),
    BlockRef(String),
    BlockRefSuspect,
}

/// 본문에서 상대 링크와 금지 문법을 찾는다. 외부 링크(스킴)·앵커는 링크로 치지 않는다.
pub fn scan_links(body: &str) -> (Vec<Link>, Vec<(usize, LinkProblem)>) {
    let mut links = Vec::new();
    let mut problems = Vec::new();
    let mut in_fence = false;
    for (i, raw) in body.lines().enumerate() {
        let ln = i + 1;
        let t = raw.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            if !in_fence {
                let lang = t.trim_start_matches(['`', '~']).trim().to_lowercase();
                if lang.starts_with("dataview") {
                    problems.push((ln, LinkProblem::Dataview));
                }
            }
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let line = INLINE_CODE.replace_all(raw, "");
        for c in WIKI.captures_iter(&line) {
            let whole = c.get(0).unwrap().as_str().to_string();
            if &c[1] == "!" {
                problems.push((ln, LinkProblem::Embed(whole)));
            } else {
                problems.push((ln, LinkProblem::Wiki(whole)));
            }
        }
        for c in MD_LINK.captures_iter(&line) {
            let target = c[3].trim_matches(['<', '>']).to_string();
            if SCHEME.is_match(&target) || target.starts_with('#') {
                continue;
            }
            if target.starts_with('/') {
                problems.push((ln, LinkProblem::Root(target)));
                continue;
            }
            if target.contains("#^") {
                problems.push((ln, LinkProblem::BlockRef(target)));
                continue;
            }
            links.push(Link {
                text: c[2].to_string(),
                target,
                line: ln,
            });
        }
        if BLOCK_SUSPECT.is_match(&line) {
            problems.push((ln, LinkProblem::BlockRefSuspect));
        }
    }
    (links, problems)
}

/// `dir`(vault 기준) 에서 본 상대 링크를 vault 기준 경로로. vault 밖이면 None.
pub fn resolve(dir: &str, target: &str) -> Option<String> {
    let target = target.split('#').next().unwrap_or(target);
    let target = percent_decode(target);
    let mut parts: Vec<&str> = if dir.is_empty() {
        Vec::new()
    } else {
        dir.split('/').collect()
    };
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn percent_decode(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(
                std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"),
                16,
            )
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Debug, Clone, Default)]
struct ConceptMeta {
    pub file: String,
    pub title: String,
    pub typ: Option<String>,
    pub date: Option<String>,
    pub deprecated: bool,
    pub description: Option<String>,
}

fn concept_meta(rel: &str, m: Option<&Mapping>) -> ConceptMeta {
    let stem = file_name(rel).trim_end_matches(".md").to_string();
    let Some(m) = m else {
        return ConceptMeta {
            file: file_name(rel).into(),
            title: stem,
            ..Default::default()
        };
    };
    let date = fm::get_str(m, "doc_date")
        .or_else(|| fm::get_path_str(m, &["time", "phenomenon_at"]))
        .or_else(|| fm::get_path_str(m, &["time", "result_at"]))
        .map(|d| d.chars().take(10).collect::<String>())
        .filter(|d| is_date(d));
    ConceptMeta {
        file: file_name(rel).into(),
        title: fm::get_str(m, "title")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(stem),
        typ: fm::get_str(m, "type"),
        date,
        deprecated: fm::get_str(m, "status").as_deref() == Some("deprecated"),
        description: fm::get_str(m, "description")
            .map(|d| d.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|d| !d.is_empty()),
    }
}

fn index_line(c: &ConceptMeta) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(d) = &c.date {
        parts.push(d.clone());
    }
    if c.deprecated {
        parts.push("지난 사실".into());
    }
    if let Some(d) = &c.description {
        parts.push(d.clone());
    }
    let title = c.title.replace(['[', ']'], "");
    if parts.is_empty() {
        format!("* [{}](./{})", title, c.file)
    } else {
        format!("* [{}](./{}) - {}", title, c.file, parts.join(" · "))
    }
}

/// 번들의 모든 `index.md` 를 만든다. 키 = vault 기준 index.md 경로.
fn generate_indexes(vault_dir: &Path, bundle: &str) -> BTreeMap<String, String> {
    let files = bundle_md_files(vault_dir, bundle);
    // 폴더 → 개념들
    let mut by_dir: BTreeMap<String, Vec<ConceptMeta>> = BTreeMap::new();
    let mut dirs: BTreeSet<String> = BTreeSet::new();
    dirs.insert(bundle.to_string());
    for rel in &files {
        if !is_concept(rel) {
            continue;
        }
        let text = std::fs::read_to_string(vault_dir.join(rel)).unwrap_or_default();
        let (front, _) = fm::split(&text);
        let dir = parent_dir(rel).to_string();
        by_dir
            .entry(dir.clone())
            .or_default()
            .push(concept_meta(rel, front.map()));
        // 조상 폴더 모두 목차 대상
        let mut d = dir.as_str();
        loop {
            dirs.insert(d.to_string());
            if d == bundle || !d.contains('/') {
                break;
            }
            d = parent_dir(d);
        }
    }
    let mut out = BTreeMap::new();
    for dir in &dirs {
        let is_root = dir == bundle;
        let mut s = String::new();
        if is_root {
            s.push_str(&format!("---\nokf_version: \"{OKF_VERSION}\"\n---\n\n"));
        }
        let heading = if is_root {
            bundle.to_string()
        } else {
            dir[bundle.len() + 1..].to_string()
        };
        s.push_str(&format!("# {heading}\n"));
        let subs: Vec<&String> = dirs
            .iter()
            .filter(|d| parent_dir(d) == dir && *d != dir)
            .collect();
        if !subs.is_empty() {
            s.push_str("\n## 폴더\n\n");
            for sd in subs {
                let name = file_name(sd);
                let n = files
                    .iter()
                    .filter(|f| is_concept(f) && f.starts_with(&format!("{sd}/")))
                    .count();
                s.push_str(&format!("* [{name}](./{name}/index.md) - {n}개\n"));
            }
        }
        let mut groups: BTreeMap<String, Vec<&ConceptMeta>> = BTreeMap::new();
        for c in by_dir.get(dir).into_iter().flatten() {
            groups
                .entry(c.typ.clone().unwrap_or_else(|| "기타".into()))
                .or_default()
                .push(c);
        }
        for (typ, mut items) in groups {
            items.sort_by(|a, b| {
                b.date
                    .cmp(&a.date)
                    .then_with(|| a.title.cmp(&b.title))
                    .then_with(|| a.file.cmp(&b.file))
            });
            s.push_str(&format!("\n## {typ}\n\n"));
            for c in items {
                s.push_str(&index_line(c));
                s.push('\n');
            }
        }
        out.insert(format!("{dir}/index.md"), s);
    }
    out
}

/// 목차를 쓴다. 바뀐 파일 수.
pub fn write_indexes(vault_dir: &Path, bundle: &str) -> std::io::Result<usize> {
    let mut n = 0;
    for (rel, content) in generate_indexes(vault_dir, bundle) {
        let p = vault_dir.join(&rel);
        if std::fs::read_to_string(&p).ok().as_deref() != Some(content.as_str()) {
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(&p, content)?;
            n += 1;
        }
    }
    Ok(n)
}

struct Checker<'a> {
    vault_dir: &'a Path,
    today: NaiveDate,
    errors: Vec<Issue>,
    warnings: Vec<Issue>,
}

impl Checker<'_> {
    fn err(&mut self, path: &str, rule: &'static str, message: impl Into<String>) {
        self.errors.push(Issue {
            severity: Severity::Error,
            path: path.into(),
            rule,
            message: message.into(),
        });
    }
    fn warn(&mut self, path: &str, rule: &'static str, message: impl Into<String>) {
        self.warnings.push(Issue {
            severity: Severity::Warning,
            path: path.into(),
            rule,
            message: message.into(),
        });
    }
}

/// vault 하나 검사 (`vault check`). `today` 는 stale_after 판정 기준.
pub fn check_vault(vault_dir: &Path, name: &str, today: NaiveDate) -> CheckReport {
    let mut c = Checker {
        vault_dir,
        today,
        errors: Vec::new(),
        warnings: Vec::new(),
    };
    let mut files = 0;
    check_index_json(&mut c, name);
    let bundles = vault_bundles(vault_dir);
    // 깨진 링크 힌트용 파일 이름 색인 (vault 전체)
    let mut by_name: HashMap<String, Vec<String>> = HashMap::new();
    for b in &bundles {
        for rel in bundle_md_files(vault_dir, b) {
            by_name
                .entry(file_name(&rel).to_string())
                .or_default()
                .push(rel);
        }
    }
    for b in &bundles {
        files += check_bundle(&mut c, b, &by_name);
    }
    CheckReport {
        vault: name.into(),
        ok: c.errors.is_empty(),
        files,
        errors: c.errors,
        warnings: c.warnings,
    }
}

fn check_index_json(c: &mut Checker, name: &str) {
    let p = c.vault_dir.join("index.json");
    let Ok(t) = std::fs::read_to_string(&p) else {
        return;
    };
    match serde_json::from_str::<serde_json::Value>(&t) {
        Ok(v) => {
            if let Some(n) = v.get("name").and_then(|x| x.as_str())
                && n != name
            {
                c.err(
                    "index.json",
                    "index_json",
                    format!("name `{n}` 이 vault 이름 `{name}` 과 다릅니다"),
                );
            }
            if let Some(topics) = v.get("topics").and_then(|t| t.as_object()) {
                let kdir = c.vault_dir.join("knowledge");
                if let Ok(rd) = std::fs::read_dir(&kdir) {
                    for e in rd.flatten() {
                        let n = e.file_name().to_string_lossy().to_string();
                        if e.path().is_dir()
                            && !n.starts_with('.')
                            && !n.starts_with('_')
                            && n != "policy"
                            && !topics.contains_key(&n)
                        {
                            c.warn(
                                "index.json",
                                "index_json",
                                format!("topic `{n}` 이 index.json topics 에 없습니다"),
                            );
                        }
                    }
                }
            }
        }
        Err(e) => c.err("index.json", "index_json", format!("JSON 파싱 실패: {e}")),
    }
}

fn check_bundle(c: &mut Checker, bundle: &str, by_name: &HashMap<String, Vec<String>>) -> usize {
    let files = bundle_md_files(c.vault_dir, bundle);
    let root_index = format!("{bundle}/index.md");
    if !c.vault_dir.join(&root_index).is_file() {
        c.err(
            &root_index,
            "missing_root_index",
            "번들 루트 index.md 가 없습니다 (`vault index` 로 생성)",
        );
    }
    let mut ids: HashMap<String, String> = HashMap::new();
    for rel in &files {
        let text = match std::fs::read_to_string(c.vault_dir.join(rel)) {
            Ok(t) => t,
            Err(e) => {
                c.err(rel, "read", format!("읽기 실패: {e}"));
                continue;
            }
        };
        let (front, body) = fm::split(&text);
        match file_name(rel) {
            "index.md" => {
                let is_root = rel == &root_index;
                match (&front, is_root) {
                    (Front::Ok(m), true) => {
                        let ver = fm::get_str(m, "okf_version");
                        if ver.as_deref() != Some(OKF_VERSION) || m.len() != 1 {
                            c.err(rel, "illegal_frontmatter", format!("번들 루트 index.md 머리말은 okf_version: \"{OKF_VERSION}\" 만 둡니다"));
                        }
                    }
                    (_, true) => c.err(
                        rel,
                        "illegal_frontmatter",
                        "번들 루트 index.md 에 okf_version 머리말이 없습니다",
                    ),
                    (Front::None, false) => {}
                    (_, false) => c.err(
                        rel,
                        "illegal_frontmatter",
                        "하위 index.md 에는 머리말을 두지 않습니다",
                    ),
                }
            }
            "log.md" => {
                if !matches!(front, Front::None) {
                    c.err(
                        rel,
                        "illegal_frontmatter",
                        "log.md 에는 머리말을 두지 않습니다",
                    );
                }
                check_log_order(c, rel, body);
            }
            _ => {
                check_concept(c, rel, &front, body, &mut ids, by_name);
            }
        }
    }
    // 목차 일치
    for (rel, want) in generate_indexes(c.vault_dir, bundle) {
        let have = std::fs::read_to_string(c.vault_dir.join(&rel)).ok();
        match have {
            None if rel == root_index => {} // 위에서 이미 오류
            None => c.err(
                &rel,
                "index_mismatch",
                "index.md 가 없습니다 (`vault index` 로 생성)",
            ),
            Some(h) if norm(&h) != norm(&want) => c.err(
                &rel,
                "index_mismatch",
                "index.md 가 생성 결과와 다릅니다 (손편집 금지, `vault index` 로 재생성)",
            ),
            _ => {}
        }
    }
    files.len()
}

fn norm(s: &str) -> String {
    s.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn check_log_order(c: &mut Checker, rel: &str, body: &str) {
    let mut prev: Option<String> = None;
    for line in body.lines() {
        if let Some(cap) = LOG_HEAD.captures(line) {
            let d = cap[1].to_string();
            if let Some(p) = &prev
                && d > *p
            {
                c.err(
                    rel,
                    "log_order",
                    format!("log.md 날짜 역순 위반: {d} 가 {p} 뒤에 있습니다 (최신순)"),
                );
            }
            prev = Some(d);
        }
    }
}

fn check_time(c: &mut Checker, rel: &str, key: &str, v: Option<String>, date_ok: bool) {
    if let Some(s) = v {
        let ok = is_iso_tz(&s) || (date_ok && is_date(&s));
        if !ok {
            c.err(
                rel,
                "iso8601",
                format!("`{key}` 은 ISO 8601+시간대여야 합니다: {s}"),
            );
        }
    }
}

fn check_by_at(c: &mut Checker, rel: &str, key: &str, v: Option<&Value>) {
    let Some(v) = v else { return };
    let Some(m) = v.as_mapping() else {
        c.err(
            rel,
            "invalid_generated",
            format!("`{key}` 은 {{ by, at }} 맵이어야 합니다"),
        );
        return;
    };
    match fm::get_str(m, "by") {
        Some(by) if BY.is_match(&by) => {}
        Some(by) => c.err(
            rel,
            "invalid_generated",
            format!("`{key}.by` 형식 오류: {by}"),
        ),
        None => c.err(rel, "invalid_generated", format!("`{key}.by` 가 없습니다")),
    }
    match fm::get_str(m, "at") {
        Some(at) if is_iso_tz(&at) => {}
        Some(at) => c.err(
            rel,
            "iso8601",
            format!("`{key}.at` 은 ISO 8601+시간대여야 합니다: {at}"),
        ),
        None => c.err(rel, "invalid_generated", format!("`{key}.at` 이 없습니다")),
    }
}

fn check_concept(
    c: &mut Checker,
    rel: &str,
    front: &Front,
    body: &str,
    ids: &mut HashMap<String, String>,
    by_name: &HashMap<String, Vec<String>>,
) {
    let m = match front {
        Front::None => {
            c.err(rel, "missing_frontmatter", "개념 파일에 머리말이 없습니다");
            None
        }
        Front::Err(e) => {
            c.err(rel, "frontmatter_parse", e.clone());
            None
        }
        Front::Ok(m) => Some(m),
    };
    if let Some(m) = m {
        if fm::get_str(m, "type")
            .filter(|s| !s.trim().is_empty())
            .is_none()
        {
            c.err(rel, "missing_type", "`type` 이 없습니다");
        }
        if let Some(v) = fm::get(m, "id") {
            match fm::scalar_str(v).filter(|s| !s.trim().is_empty()) {
                None => c.err(rel, "empty_id", "`id` 가 비어 있습니다"),
                Some(id) => {
                    if let Some(prev) = ids.get(&id) {
                        c.err(rel, "duplicate_id", format!("`id` 중복: {id} ({prev})"));
                    } else {
                        ids.insert(id, rel.to_string());
                    }
                }
            }
        }
        if let Some(s) = fm::get(m, "status") {
            let s = fm::scalar_str(s).unwrap_or_default();
            if !STATUSES.contains(&s.as_str()) {
                c.err(
                    rel,
                    "invalid_status",
                    format!("`status` 는 draft|stable|deprecated: {s}"),
                );
            }
        }
        check_by_at(c, rel, "generated", fm::get(m, "generated"));
        check_by_at(c, rel, "verified", fm::get(m, "verified"));
        if let Some(r) = fm::get(m, "relations") {
            match r.as_sequence() {
                None => c.err(
                    rel,
                    "invalid_relations",
                    "`relations` 는 [{ rel, to }] 목록이어야 합니다",
                ),
                Some(seq) => {
                    for (i, it) in seq.iter().enumerate() {
                        let ok = it.as_mapping().is_some_and(|mm| {
                            fm::get_str(mm, "rel").is_some_and(|s| !s.trim().is_empty())
                                && fm::get_str(mm, "to").is_some_and(|s| !s.trim().is_empty())
                        });
                        if !ok {
                            c.err(
                                rel,
                                "invalid_relations",
                                format!("`relations[{i}]` 에 rel · to 가 필요합니다"),
                            );
                        }
                    }
                }
            }
        }
        if let Some(s) = fm::get(m, "sources") {
            match s.as_sequence() {
                None => c.err(rel, "invalid_sources", "`sources` 는 목록이어야 합니다"),
                Some(seq) => {
                    for (i, it) in seq.iter().enumerate() {
                        let ok = it
                            .as_mapping()
                            .and_then(|mm| fm::get_str(mm, "resource"))
                            .is_some_and(|s| !s.trim().is_empty());
                        if !ok {
                            c.err(
                                rel,
                                "invalid_sources",
                                format!("`sources[{i}].resource` 가 필요합니다"),
                            );
                        }
                        if let Some(lm) = it
                            .as_mapping()
                            .and_then(|mm| fm::get_str(mm, "last_modified"))
                        {
                            check_time(c, rel, "sources[].last_modified", Some(lm), true);
                        }
                    }
                }
            }
        }
        if let Some(ch) = fm::get(m, "changes") {
            match ch.as_sequence() {
                None => c.err(
                    rel,
                    "invalid_changes",
                    "`changes` 는 [{ at, what }] 목록이어야 합니다",
                ),
                Some(seq) => {
                    for (i, it) in seq.iter().enumerate() {
                        let entry = it.as_mapping();
                        let what = entry.and_then(|mm| fm::get_str(mm, "what"));
                        let at = entry.and_then(|mm| fm::get_str(mm, "at"));
                        if what.is_none_or(|s| s.trim().is_empty())
                            || !at.is_some_and(|s| is_iso_tz(&s))
                        {
                            c.err(
                                rel,
                                "invalid_changes",
                                format!(
                                    "`changes[{i}]` 에 at(ISO 8601+시간대) · what 이 필요합니다"
                                ),
                            );
                        }
                    }
                }
            }
        }
        check_time(
            c,
            rel,
            "time.phenomenon_at",
            fm::get_path_str(m, &["time", "phenomenon_at"]),
            false,
        );
        check_time(
            c,
            rel,
            "time.result_at",
            fm::get_path_str(m, &["time", "result_at"]),
            false,
        );
        check_time(
            c,
            rel,
            "qualifiers.valid_from",
            fm::get_path_str(m, &["qualifiers", "valid_from"]),
            true,
        );
        check_time(
            c,
            rel,
            "qualifiers.valid_to",
            fm::get_path_str(m, &["qualifiers", "valid_to"]),
            true,
        );
        check_time(c, rel, "stale_after", fm::get_str(m, "stale_after"), true);
        if let Some(d) = fm::get_str(m, "doc_date")
            && !is_date(&d)
        {
            c.err(rel, "iso8601", format!("`doc_date` 는 YYYY-MM-DD: {d}"));
        }
        if fm::get_str(m, "title")
            .filter(|s| !s.trim().is_empty())
            .is_none()
        {
            c.warn(rel, "missing_title", "`title` 이 없습니다");
        }
        if let Some(sa) = fm::get_str(m, "stale_after").and_then(|s| parse_time(&s))
            && sa.date_naive() < c.today
        {
            c.warn(
                rel,
                "stale",
                format!("재검증 기한(stale_after {}) 이 지났습니다", sa.date_naive()),
            );
        }
    }
    let (links, problems) = scan_links(body);
    for (ln, p) in problems {
        match p {
            LinkProblem::Wiki(w) => c.err(rel, "wikilink", format!("{ln}행: 위키링크 금지 {w}")),
            LinkProblem::Embed(w) => c.err(rel, "embed", format!("{ln}행: 임베드 금지 {w}")),
            LinkProblem::Dataview => c.err(rel, "dataview", format!("{ln}행: Dataview 쿼리 금지")),
            LinkProblem::Root(t) => c.err(
                rel,
                "root_link",
                format!("{ln}행: `/` 루트 경로 링크 금지 ({t})"),
            ),
            LinkProblem::BlockRef(t) => c.err(
                rel,
                "block_ref",
                format!("{ln}행: 블록 참조 링크 금지 ({t})"),
            ),
            LinkProblem::BlockRefSuspect => c.warn(
                rel,
                "block_ref_suspect",
                format!("{ln}행: 블록 참조(^id) 의심"),
            ),
        }
    }
    for l in links {
        let target_ok = resolve(parent_dir(rel), &l.target)
            .map(|p| c.vault_dir.join(p).exists())
            .unwrap_or(false);
        if !target_ok {
            let name = file_name(l.target.split('#').next().unwrap_or(&l.target)).to_string();
            let hint = by_name
                .get(&name)
                .and_then(|v| v.first())
                .map(|p| format!(" — 옮겨진 듯: {p}"))
                .unwrap_or_default();
            c.warn(
                rel,
                "broken_link",
                format!("{}행: 깨진 상대 링크 {}{hint}", l.line, l.target),
            );
        }
    }
}

/// log.md 에 항목을 더한다 (`## YYYY-MM-DD` 최신순, 500줄 상한).
pub fn append_log(path: &Path, date: &str, line: &str) -> std::io::Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if lines.is_empty() {
        lines.push("# log".into());
    }
    let head = format!("## {date}");
    let pos = lines.iter().position(|l| l.trim() == head);
    match pos {
        Some(i) => {
            // 제목 다음 빈 줄 뒤에 넣는다
            let at = if lines.get(i + 1).is_some_and(|l| l.trim().is_empty()) {
                i + 2
            } else {
                i + 1
            };
            lines.insert(at, line.to_string());
        }
        None => {
            // 첫 날짜 제목 앞(최신순)
            let first = lines
                .iter()
                .position(|l| LOG_HEAD.is_match(l))
                .unwrap_or(lines.len());
            let block = vec![head, String::new(), line.to_string(), String::new()];
            let mut at = first;
            if at == lines.len() && lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
                at = lines.len();
            }
            for (k, l) in block.into_iter().enumerate() {
                lines.insert(at + k, l);
            }
        }
    }
    lines.truncate(LOG_MAX_LINES);
    let mut out = lines.join("\n");
    out.push('\n');
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(path, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_problems() {
        let body = "[a](./a.md) [b](../t/b.md#x) [ext](https://x.y) [r](/abs.md) [[wiki]] ![[emb]] [br](./a.md#^blk)\n`[[code]]`\n```dataview\nLIST\n```\n```\n[[in fence]]\n```\n끝 ^abc12\n";
        let (links, probs) = scan_links(body);
        assert_eq!(
            links.iter().map(|l| l.target.as_str()).collect::<Vec<_>>(),
            vec!["./a.md", "../t/b.md#x"]
        );
        assert!(probs.iter().any(|(_, p)| matches!(p, LinkProblem::Root(_))));
        assert!(probs.iter().any(|(_, p)| matches!(p, LinkProblem::Wiki(_))));
        assert!(
            probs
                .iter()
                .any(|(_, p)| matches!(p, LinkProblem::Embed(_)))
        );
        assert!(
            probs
                .iter()
                .any(|(_, p)| matches!(p, LinkProblem::BlockRef(_)))
        );
        assert!(
            probs
                .iter()
                .any(|(_, p)| matches!(p, LinkProblem::Dataview))
        );
        assert!(
            probs
                .iter()
                .any(|(_, p)| matches!(p, LinkProblem::BlockRefSuspect))
        );
        assert_eq!(
            probs
                .iter()
                .filter(|(_, p)| matches!(p, LinkProblem::Wiki(_)))
                .count(),
            1
        );
    }

    #[test]
    fn resolve_paths() {
        assert_eq!(
            resolve("knowledge/a", "./b.md").as_deref(),
            Some("knowledge/a/b.md")
        );
        assert_eq!(
            resolve("knowledge/a", "../c/d.md#h").as_deref(),
            Some("knowledge/c/d.md")
        );
        assert_eq!(resolve("knowledge", "../../x.md"), None);
        assert_eq!(resolve("k", "a%20b.md").as_deref(), Some("k/a b.md"));
    }

    #[test]
    fn iso() {
        assert!(is_iso_tz("2026-12-09T12:40:00+09:00"));
        assert!(is_iso_tz("2026-12-09T12:40:00Z"));
        assert!(is_iso_tz("2026-12-09T12:40+0900"));
        assert!(!is_iso_tz("2026-12-09T12:40:00"));
        assert!(!is_iso_tz("2026-12-09"));
        assert!(parse_time("2026-12-09").is_some());
    }

    #[test]
    fn log_append_newest_first() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("log.md");
        append_log(&p, "2026-12-01", "- a").unwrap();
        append_log(&p, "2026-12-03", "- b").unwrap();
        append_log(&p, "2026-12-03", "- c").unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        let i3 = t.find("## 2026-12-03").unwrap();
        let i1 = t.find("## 2026-12-01").unwrap();
        assert!(i3 < i1);
        assert!(t.find("- c").unwrap() < t.find("- b").unwrap());
    }

    #[test]
    fn unreadable_log_is_left_alone() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("log.md");
        let bytes = b"# log\n## 2026-12-01\n- \xff\n".to_vec();
        std::fs::write(&p, &bytes).unwrap();
        assert!(append_log(&p, "2026-12-03", "- b").is_err());
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
    }
}
