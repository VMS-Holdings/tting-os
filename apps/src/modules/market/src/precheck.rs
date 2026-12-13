//! 설치 사전 검사 (03 §5-1 · 경계 ⑮). 하나라도 걸리면 로컬에 아무것도 쓰지 않는다.

use std::collections::{BTreeMap, BTreeSet};

use tting_os_base::{AppError, AppResult};
use tting_os_tting::port::{Snapshot, WorkflowSnapshot};

const ALLOWED_EXT: [&str; 10] = [
    "md", "txt", "json", "yaml", "yml", "csv", "png", "jpg", "svg", "pdf",
];
const MAX_BYTES: usize = 50 * 1024 * 1024;
const MAX_FILES: usize = 1000;
/// tting-os 가 로컬로 옮길 줄 아는 Task 종류. 나머지는 꺼진 채로 둔다.
const KNOWN_TASKS: [&str; 7] = [
    "AGENT",
    "PROMPT",
    "TOOL_CALL",
    "MCP",
    "CONDITION",
    "TRANSFORM",
    "NOTIFY",
];

fn fail(key: &'static str, name: &str, value: &str) -> AppError {
    AppError::invalid(format!("{key}: {value}")).keyed(key, name, value)
}

fn safe_path(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.contains(':')
        && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

/// 통과하면 꺼 둘 Task 키 목록을 돌려준다.
pub fn check(s: &Snapshot) -> AppResult<Vec<String>> {
    if s.skill_files.len() > MAX_FILES {
        return Err(fail(
            "server.error.market_too_large",
            "limit",
            &MAX_FILES.to_string(),
        ));
    }
    let mut total = 0usize;
    for f in &s.skill_files {
        if !safe_path(&f.path) {
            return Err(fail("server.error.market_bad_path", "file", &f.path));
        }
        let ext = f
            .path
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !ALLOWED_EXT.contains(&ext.as_str()) {
            return Err(fail("server.error.market_executable_file", "file", &f.path));
        }
        if tting_os_scrub::has_secret(&f.content) {
            return Err(fail("server.error.market_secret_found", "file", &f.path));
        }
        total += f.content.len();
    }
    if total > MAX_BYTES {
        return Err(fail("server.error.market_too_large", "limit", "50MB"));
    }
    if let Some(a) = &s.agent
        && tting_os_scrub::has_secret(&a.system_prompt)
    {
        return Err(fail(
            "server.error.market_secret_found",
            "file",
            "system_prompt",
        ));
    }
    match &s.workflow {
        Some(w) => check_workflow(w),
        None => Ok(vec![]),
    }
}

fn check_workflow(w: &WorkflowSnapshot) -> AppResult<Vec<String>> {
    let text = serde_json::to_string(w)?;
    if tting_os_scrub::has_secret(&text) {
        return Err(fail("server.error.market_secret_found", "file", "workflow"));
    }
    let keys: BTreeSet<&str> = w.tasks.iter().map(|t| t.key.as_str()).collect();
    let mut next: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for e in &w.edges {
        if !keys.contains(e.from.as_str()) || !keys.contains(e.to.as_str()) {
            return Err(fail("server.error.market_bad_workflow", "task", &e.to));
        }
        next.entry(&e.from).or_default().push(&e.to);
    }
    if let Some(k) = cycle(&keys, &next) {
        return Err(fail("server.error.market_bad_workflow", "task", k));
    }
    Ok(w.tasks
        .iter()
        .filter(|t| !KNOWN_TASKS.contains(&t.kind.as_str()))
        .map(|t| t.key.clone())
        .collect())
}

fn cycle<'a>(keys: &BTreeSet<&'a str>, next: &BTreeMap<&'a str, Vec<&'a str>>) -> Option<&'a str> {
    fn visit<'a>(
        k: &'a str,
        next: &BTreeMap<&'a str, Vec<&'a str>>,
        mark: &mut BTreeMap<&'a str, u8>,
    ) -> Option<&'a str> {
        match mark.get(k) {
            Some(1) => return Some(k),
            Some(2) => return None,
            _ => {}
        }
        mark.insert(k, 1);
        for n in next.get(k).into_iter().flatten() {
            if let Some(c) = visit(n, next, mark) {
                return Some(c);
            }
        }
        mark.insert(k, 2);
        None
    }
    let mut mark = BTreeMap::new();
    keys.iter().find_map(|k| visit(k, next, &mut mark))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snap(v: serde_json::Value) -> Snapshot {
        let mut base = json!({"sku_id": "s1", "revision": 1, "kind": "SKILL"});
        base.as_object_mut()
            .unwrap()
            .extend(v.as_object().unwrap().clone());
        serde_json::from_value(base).unwrap()
    }

    #[test]
    fn executable_and_paths() {
        let ok = snap(
            json!({"skill_files": [{"path": "SKILL.md", "content": "# hi"}, {"path": "ref/a.csv", "content": "a,b"}]}),
        );
        assert!(check(&ok).unwrap().is_empty());
        let sh = snap(json!({"skill_files": [{"path": "run.sh", "content": "echo"}]}));
        assert_eq!(
            check(&sh).unwrap_err().key(),
            Some("server.error.market_executable_file")
        );
        for p in ["../x.md", "/etc/x.md", "a/./b.md", "C:x.md"] {
            let bad = snap(json!({"skill_files": [{"path": p, "content": ""}]}));
            assert_eq!(
                check(&bad).unwrap_err().key(),
                Some("server.error.market_bad_path"),
                "{p}"
            );
        }
    }

    #[test]
    fn secrets_and_size() {
        let token = format!("ghp_{}", "a1B2".repeat(9));
        let s =
            snap(json!({"skill_files": [{"path": "SKILL.md", "content": format!("use {token}")}]}));
        assert_eq!(
            check(&s).unwrap_err().key(),
            Some("server.error.market_secret_found")
        );
        let many: Vec<_> = (0..1001)
            .map(|i| json!({"path": format!("f{i}.md"), "content": ""}))
            .collect();
        assert_eq!(
            check(&snap(json!({"skill_files": many})))
                .unwrap_err()
                .key(),
            Some("server.error.market_too_large")
        );
    }

    #[test]
    fn workflow_cycle_and_unknown_kind() {
        let w = |edges: serde_json::Value| {
            snap(json!({"kind": "WORKFLOW", "workflow": {
                "tasks": [{"key": "a", "kind": "AGENT"}, {"key": "b", "kind": "FILE"}],
                "edges": edges,
            }}))
        };
        assert_eq!(
            check(&w(json!([{"from": "a", "to": "b"}]))).unwrap(),
            vec!["b"]
        );
        assert_eq!(
            check(&w(
                json!([{"from": "a", "to": "b"}, {"from": "b", "to": "a"}])
            ))
            .unwrap_err()
            .key(),
            Some("server.error.market_bad_workflow")
        );
    }
}
