//! 이미 있는 지식 파일 다시 쓰기 — 같은 말이면 근거만 더하고, 바뀌었으면 본문(「지금」)을 고치고 머리말 `changes`(「바뀐 것」)에 한 줄을 남긴다.
//!
//! 본문은 지금 맞는 것 한두 문장이다. `changes` 가 없는 옛 파일은 본문 한 줄이 그대로 「지금」이다.

use std::path::Path;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use serde_yaml::Mapping;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_vault::{fm, kst_iso};

/// 한 지식에 남기는 근거 수. 넘치면 「바뀐 것」이 가리키지 않는 오래된 것부터 뺀다.
const SOURCES_MAX: usize = 40;
const DESCRIPTION_MAX: usize = 200;

pub(crate) struct Evidence<'a> {
    pub fact_key: Option<&'a str>,
    pub value: Option<&'a str>,
    pub sources: &'a Value,
    /// 머리말에 쓸 `[{rel, to}]` (대상은 urn).
    pub relations: &'a [Value],
    pub at: DateTime<Utc>,
    /// 이 근거를 만든 작업 (`run:<id>` · `task:<id>`).
    pub by: Option<&'a str>,
}

pub(crate) enum Change {
    Evidence,
    /// 「지금」을 고친다. `overturns` 면 옛 내용을 뒤집은 것이라 `was` 로 남긴다.
    Rewrite {
        now: String,
        what: String,
        why: Option<String>,
        title: Option<String>,
        overturns: bool,
    },
}

fn ys(s: &str) -> serde_yaml::Value {
    serde_yaml::Value::String(s.into())
}

fn yv(v: &Value) -> serde_yaml::Value {
    serde_yaml::to_value(v).unwrap_or(serde_yaml::Value::Null)
}

fn list(m: &Mapping, key: &str) -> Vec<Value> {
    fm::get(m, key)
        .map(fm::to_json)
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn entries(sources: &Value) -> Vec<Value> {
    sources
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let mut o = serde_json::Map::new();
            o.insert("id".into(), Value::Null);
            o.insert("resource".into(), json!(text(s, "resource")?));
            for k in ["title", "quote"] {
                if let Some(v) = text(s, k) {
                    o.insert(k.into(), json!(v));
                }
            }
            Some(Value::Object(o))
        })
        .collect()
}

fn next_id(sources: &[Value]) -> usize {
    sources
        .iter()
        .filter_map(|s| text(s, "id")?.strip_prefix('s')?.parse::<usize>().ok())
        .max()
        .unwrap_or(0)
        + 1
}

/// `incoming` 을 `sources` 에 합치고(같은 resource 는 하나) 「바뀐 것」이 가리킬 근거의 id 를 돌려준다.
fn merge_sources(sources: &mut Vec<Value>, incoming: &Value) -> Option<String> {
    let mut n = next_id(sources);
    for s in sources.iter_mut().filter(|s| text(s, "id").is_none()) {
        s["id"] = json!(format!("s{n}"));
        n += 1;
    }
    let mut cited: Vec<(bool, String)> = Vec::new();
    for mut e in entries(incoming) {
        let resource = e["resource"].as_str().unwrap_or_default().to_string();
        let id = match sources
            .iter()
            .find(|s| text(s, "resource") == Some(&resource))
        {
            Some(old) => text(old, "id").unwrap_or_default().to_string(),
            None => {
                let id = format!("s{n}");
                n += 1;
                e["id"] = json!(id);
                sources.push(e);
                id
            }
        };
        cited.push((resource.starts_with("http"), id));
    }
    cited
        .iter()
        .find(|(link, _)| *link)
        .or(cited.first())
        .map(|(_, id)| id.clone())
}

fn trim_sources(sources: &mut Vec<Value>, changes: &[Value]) {
    let mut i = 0;
    while sources.len() > SOURCES_MAX && i < sources.len() {
        let id = text(&sources[i], "id");
        if changes.iter().any(|c| text(c, "source") == id) {
            i += 1;
        } else {
            sources.remove(i);
        }
    }
}

/// 「바뀐 것」 한 줄. `why` 는 까닭, `was` 는 뒤집힌 옛 내용.
fn change_entry(
    at: DateTime<Utc>,
    what: &str,
    (why, was): (Option<&str>, Option<&str>),
    source: Option<&str>,
    by: Option<&str>,
) -> Value {
    let mut c = json!({"at": kst_iso(at), "what": clip_line(what, DESCRIPTION_MAX)});
    let rest = [
        ("why", why.map(|w| clip_line(w, DESCRIPTION_MAX))),
        ("was", was.map(str::to_string)),
        ("source", source.map(str::to_string)),
        ("by", by.map(str::to_string)),
    ];
    for (k, v) in rest {
        if let Some(v) = v.filter(|v| !v.trim().is_empty()) {
            c[k] = json!(v);
        }
    }
    c
}

fn put_list(m: &mut Mapping, key: &str, v: Vec<Value>) {
    if !v.is_empty() {
        m.insert(ys(key), yv(&Value::Array(v)));
    }
}

/// 새 지식 파일의 `sources` · `changes`: 근거에 id 를 달고, 처음 적은 말(`said`)을 「바뀐 것」 첫 줄로 둔다.
pub(crate) fn start(m: &mut Mapping, ev: &Evidence<'_>, said: &str) {
    let mut sources = Vec::new();
    let cited = merge_sources(&mut sources, ev.sources);
    put_list(m, "sources", sources);
    put_list(
        m,
        "changes",
        vec![change_entry(
            ev.at,
            said,
            (None, None),
            cited.as_deref(),
            ev.by,
        )],
    );
}

fn merge_relations(m: &mut Mapping, incoming: &[Value]) {
    let own = fm::get_str(m, "urn_id");
    let mut rels = list(m, "relations");
    for r in incoming {
        if !rels.contains(r) && text(r, "to") != own.as_deref() {
            rels.push(r.clone());
        }
    }
    put_list(m, "relations", rels);
}

pub(crate) fn apply(
    vault_root: &Path,
    path: &str,
    ev: &Evidence<'_>,
    change: &Change,
    verified_by: &str,
    now_iso: &str,
) -> AppResult<()> {
    let file = std::fs::read_to_string(vault_root.join(path))
        .map_err(|e| AppError::not_found(format!("{path}: {e}")))?;
    let (front, body) = fm::split(&file);
    let mut m = front
        .map()
        .cloned()
        .ok_or_else(|| AppError::invalid(format!("{path}: no front matter")))?;
    let old_now = body.trim().to_string();
    let mut sources = list(&m, "sources");
    let cited = merge_sources(&mut sources, ev.sources);
    let mut changes = list(&m, "changes");
    if m.get(ys("fact_key")).is_none()
        && let Some(f) = ev.fact_key
    {
        m.insert(ys("fact_key"), ys(f));
    }
    merge_relations(&mut m, ev.relations);
    let mut new_body = format!("{old_now}\n");
    let mut log = None;
    if let Change::Rewrite {
        now,
        what,
        why,
        title,
        overturns,
    } = change
    {
        if changes.is_empty() {
            // 옛 한 줄 파일: 처음 적힌 말을 첫 줄로 남긴다
            let first = fm::get_path_str(&m, &["time", "phenomenon_at"])
                .or_else(|| fm::get_path_str(&m, &["generated", "at"]))
                .and_then(|t| tting_task_manager_vault::okf::parse_time(&t));
            if let Some(at) = first {
                let origin = sources.first().and_then(|s| text(s, "id"));
                changes.push(change_entry(at, &old_now, (None, None), origin, None));
            }
        }
        let was = overturns.then_some(old_now.as_str());
        changes.push(change_entry(
            ev.at,
            what,
            (why.as_deref(), was),
            cited.as_deref(),
            ev.by,
        ));
        let now = now.trim();
        new_body = format!("{now}\n");
        if let Some(t) = title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            m.insert(ys("title"), ys(t));
        }
        let desc = clip_line(now, DESCRIPTION_MAX);
        if fm::get_str(&m, "title").as_deref() != Some(desc.as_str()) {
            m.insert(ys("description"), ys(&desc));
        }
        if let Some(v) = ev.value {
            m.insert(ys("value"), ys(v));
        }
        m.insert(ys("doc_date"), ys(&now_iso[..10]));
        let mut t = fm::get(&m, "time")
            .and_then(|t| t.as_mapping().cloned())
            .unwrap_or_default();
        t.insert(ys("phenomenon_at"), ys(&kst_iso(ev.at)));
        t.insert(ys("result_at"), ys(now_iso));
        m.insert(ys("time"), serde_yaml::Value::Mapping(t));
        let mut v = Mapping::new();
        v.insert(ys("by"), ys(verified_by));
        v.insert(ys("at"), ys(now_iso));
        m.insert(ys("verified"), serde_yaml::Value::Mapping(v));
        log = Some((&now_iso[..10], "고침"));
    }
    trim_sources(&mut sources, &changes);
    put_list(&mut m, "sources", sources);
    put_list(&mut m, "changes", changes);
    tting_task_manager_vault::write::rewrite_concept(vault_root, path, &m, &new_body, log)
}

pub(crate) fn changes_of(frontmatter: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = frontmatter
        .get("changes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    out.sort_by(|a, b| text(b, "at").cmp(&text(a, "at")));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "---\ntype: fact\nid: fact-close\nurn_id: unv:fact:0123456789ab\ntitle: 마감은 D+1 이다\nstatus: stable\ntime:\n  phenomenon_at: 2026-12-08T10:00:00+09:00\nsources:\n- resource: https://linear.app/acme/issue/ADS-412\ngenerated:\n  by: tting-task-manager/0123456789\n  at: 2026-12-08T10:00:00+09:00\n---\n\n마감은 D+1 이다\n";

    fn vault() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("work/knowledge/ads-billing");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fact-close.md"), OLD).unwrap();
        d
    }

    fn read(d: &tempfile::TempDir) -> (Value, String) {
        let t = std::fs::read_to_string(d.path().join(PATH)).unwrap();
        let (f, body) = fm::split(&t);
        (
            fm::to_json(&serde_yaml::Value::Mapping(f.map().unwrap().clone())),
            body.trim().to_string(),
        )
    }

    const PATH: &str = "work/knowledge/ads-billing/fact-close.md";

    #[test]
    fn same_words_only_add_the_source() {
        let d = vault();
        let sources =
            json!([{"resource": "https://acme.slack.com/archives/C1/p1", "quote": "D+1 마감"}]);
        let ev = Evidence {
            fact_key: Some("ads-billing:billing.close"),
            value: None,
            sources: &sources,
            relations: &[],
            at: "2026-12-10T01:00:00Z".parse().unwrap(),
            by: None,
        };
        apply(
            d.path(),
            PATH,
            &ev,
            &Change::Evidence,
            "process:auto-save",
            "2026-12-10T10:00:00+09:00",
        )
        .unwrap();
        let (f, body) = read(&d);
        assert_eq!(body, "마감은 D+1 이다");
        assert_eq!(f["sources"].as_array().unwrap().len(), 2);
        assert_eq!(f["sources"][0]["id"], "s1");
        assert_eq!(f["sources"][1]["id"], "s2");
        assert_eq!(f["fact_key"], "ads-billing:billing.close");
        assert!(f.get("changes").is_none() && f.get("verified").is_none());
        apply(
            d.path(),
            PATH,
            &ev,
            &Change::Evidence,
            "process:auto-save",
            "2026-12-10T10:00:00+09:00",
        )
        .unwrap();
        assert_eq!(
            read(&d).0["sources"].as_array().unwrap().len(),
            2,
            "같은 근거는 한 번"
        );
    }

    #[test]
    fn an_overturn_moves_the_old_words_into_changes() {
        let d = vault();
        let sources = json!([{"resource": "run:R1", "title": "Run"}, {"resource": "https://github.com/acme/ads-billing/pull/231"}]);
        let rels = [json!({"rel": "produced_by", "to": "unv:episode:0123456789ab"})];
        let ev = Evidence {
            fact_key: None,
            value: Some("D+2"),
            sources: &sources,
            relations: &rels,
            at: "2026-12-15T01:00:00Z".parse().unwrap(),
            by: Some("run:R1"),
        };
        let change = Change::Rewrite {
            now: "마감은 D+2 이다.".into(),
            what: "마감을 D+1 에서 D+2 로".into(),
            why: Some("정정 요청이 D+1 에 몰려서".into()),
            title: Some("청구 마감".into()),
            overturns: true,
        };
        apply(
            d.path(),
            PATH,
            &ev,
            &change,
            "process:auto-save",
            "2026-12-15T10:00:00+09:00",
        )
        .unwrap();
        let (f, body) = read(&d);
        assert_eq!(body, "마감은 D+2 이다.");
        assert_eq!(f["title"], "청구 마감");
        assert_eq!(f["value"], "D+2");
        let ch = changes_of(&f);
        assert_eq!(ch.len(), 2, "{ch:?}");
        assert_eq!(ch[0]["what"], "마감을 D+1 에서 D+2 로");
        assert_eq!(ch[0]["was"], "마감은 D+1 이다");
        assert_eq!(ch[0]["source"], "s3", "링크가 있는 근거를 가리킨다");
        assert_eq!(ch[0]["by"], "run:R1");
        assert_eq!(ch[1]["what"], "마감은 D+1 이다");
        assert_eq!(ch[1]["source"], "s1");
        assert_eq!(f["relations"][0]["rel"], "produced_by");
        assert_eq!(f["verified"]["by"], "process:auto-save");
        let log = std::fs::read_to_string(d.path().join("work/knowledge/log.md")).unwrap();
        assert!(
            log.contains("- 고침 [청구 마감](./ads-billing/fact-close.md)"),
            "{log}"
        );
    }
}
