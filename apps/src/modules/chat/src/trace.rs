//! 지연 트랜스크립트 뷰어. DB 에는 한 줄 요약만 두고,
//! 펼칠 때만 `~/.claude/projects/**/<claude_session_id>.jsonl` 을 읽어 Changes · Command · McpHead 로 만든다.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};

const MAX_LINES: usize = 400;
const COST_STATE: &str = "cost-state";

pub(crate) fn projects_dir() -> PathBuf {
    tting_task_manager_platform::ClaudeHome::from_env()
        .dir
        .join("projects")
}

/// 끝난 CLI 가 마지막으로 남긴 `cost-state` 줄: 앞 CLI 들의 것까지 이은 누적 비용(`totalCostUSD`)과 토큰(`modelUsage`).
pub(crate) fn last_cost(root: &Path, claude_session_id: &str) -> Option<Value> {
    let path = transcript_files(root, claude_session_id)
        .into_iter()
        .next()?;
    let bytes = std::fs::read(path).ok()?;
    String::from_utf8_lossy(&bytes)
        .lines()
        .rev()
        .filter(|l| l.contains(COST_STATE))
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v["type"] == COST_STATE)
}

/// 세션 JSONL 과 서브에이전트 JSONL 들.
pub(crate) fn transcript_files(root: &Path, claude_session_id: &str) -> Vec<PathBuf> {
    let name = format!("{claude_session_id}.jsonl");
    let mut out = Vec::new();
    for e in walkdir::WalkDir::new(root)
        .max_depth(2)
        .into_iter()
        .flatten()
    {
        if e.file_name().to_string_lossy() == name {
            out.push(e.path().to_path_buf());
            let sub = e.path().with_extension("").join("subagents");
            for s in walkdir::WalkDir::new(sub)
                .max_depth(1)
                .into_iter()
                .flatten()
            {
                if s.path().extension().is_some_and(|x| x == "jsonl") {
                    out.push(s.path().to_path_buf());
                }
            }
            break;
        }
    }
    out
}

/// 파일 내용에서 도구 호출(입력)과 결과를 찾는다.
fn find_tool(text: &str, tool_id: &str) -> Option<(String, Value, Option<(bool, String, Value)>)> {
    let mut call: Option<(String, Value)> = None;
    let mut result = None;
    for line in text.lines() {
        if !line.contains(tool_id) {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        for b in v
            .pointer("/message/content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            match b.get("type").and_then(Value::as_str) {
                Some("tool_use") if b.get("id").and_then(Value::as_str) == Some(tool_id) => {
                    call = Some((
                        b.get("name").and_then(Value::as_str).unwrap_or("").into(),
                        b.get("input").cloned().unwrap_or(json!({})),
                    ));
                }
                Some("tool_result")
                    if b.get("tool_use_id").and_then(Value::as_str) == Some(tool_id) =>
                {
                    let extra = v.get("toolUseResult").cloned().unwrap_or(Value::Null);
                    result = Some((
                        b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                        crate::claude::content_text(b.get("content").unwrap_or(&Value::Null)),
                        extra,
                    ));
                }
                _ => {}
            }
        }
    }
    call.map(|(n, i)| (n, i, result))
}

/// 엔진의 기록에 남은 도구 입력 전부 (기록은 한 번만 읽는다).
pub(crate) fn inputs_of(
    root: &Path,
    claude_session_id: &str,
    tool_ids: &[&str],
) -> HashMap<String, Value> {
    let mut out = HashMap::new();
    for p in transcript_files(root, claude_session_id) {
        let Ok(text) = std::fs::read_to_string(p) else {
            continue;
        };
        for id in tool_ids {
            if !out.contains_key(*id)
                && let Some((_, input, _)) = find_tool(&text, id)
            {
                out.insert((*id).to_owned(), input);
            }
        }
    }
    out
}

fn cap_lines(lines: Vec<String>) -> (Vec<String>, bool) {
    let truncated = lines.len() > MAX_LINES;
    (lines.into_iter().take(MAX_LINES).collect(), truncated)
}

/// 비밀이 든 줄이 하나라도 있으면 diff 를 통째로 가린다.
fn masked(lines: Vec<String>) -> (Vec<String>, bool) {
    if lines
        .iter()
        .any(|l| tting_task_manager_scrub::has_secret(l))
    {
        (vec![tting_task_manager_scrub::MASK.to_string()], true)
    } else {
        (lines, false)
    }
}

fn diff_lines(name: &str, input: &Value) -> Vec<String> {
    let s = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("");
    let pair = |old: &str, new: &str| -> Vec<String> {
        old.lines()
            .map(|l| format!("-{l}"))
            .chain(new.lines().map(|l| format!("+{l}")))
            .collect()
    };
    match name {
        "Write" => s("content").lines().map(|l| format!("+{l}")).collect(),
        "Edit" => pair(s("old_string"), s("new_string")),
        "MultiEdit" => input
            .get("edits")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(|e| {
                let mut v = pair(
                    e.get("old_string").and_then(Value::as_str).unwrap_or(""),
                    e.get("new_string").and_then(Value::as_str).unwrap_or(""),
                );
                v.push("@@".into());
                v
            })
            .collect(),
        "NotebookEdit" => s("new_source").lines().map(|l| format!("+{l}")).collect(),
        _ => vec![],
    }
}

/// 도구 단계 → 화면 모양.
pub(crate) fn shape(name: &str, input: &Value, result: Option<(bool, String, Value)>) -> Value {
    let (is_error, out) = result
        .as_ref()
        .map(|(e, t, _)| (*e, t.clone()))
        .unwrap_or((false, String::new()));
    let out_lines = |t: &str| {
        cap_lines(
            tting_task_manager_scrub::scrub(t)
                .lines()
                .map(String::from)
                .collect(),
        )
    };
    if matches!(name, "Write" | "Edit" | "MultiEdit" | "NotebookEdit") {
        let (lines, secret) = masked(diff_lines(name, input));
        let (lines, truncated) = cap_lines(lines);
        return json!({
            "kind": "changes", "tool": name,
            "file": input.get("file_path").or_else(|| input.get("notebook_path")).and_then(Value::as_str),
            "diff": lines, "truncated": truncated, "secret_masked": secret, "is_error": is_error,
        });
    }
    if let Some(rest) = name.strip_prefix("mcp__") {
        let (server, tool) = rest.split_once("__").unwrap_or((rest, ""));
        let (lines, truncated) = out_lines(&out);
        let input: Value =
            serde_json::from_str(&tting_task_manager_scrub::scrub(&input.to_string()))
                .unwrap_or(Value::Null);
        return json!({"kind": "mcp", "server": server, "tool": tool, "input": input, "result": lines, "truncated": truncated, "is_error": is_error});
    }
    let command = match input.get("command").and_then(Value::as_str) {
        Some(c) => c.to_string(),
        None => format!("{name} {}", crate::loop_guard::stable_json(input)),
    };
    let (lines, truncated) = out_lines(&out);
    json!({
        "kind": "command", "tool": name, "command": tting_task_manager_scrub::scrub(&command),
        "description": input.get("description").and_then(Value::as_str),
        "output": lines, "truncated": truncated, "is_error": is_error,
    })
}

pub(crate) fn trace(root: &Path, claude_session_id: &str, tool_id: &str) -> AppResult<Value> {
    for f in transcript_files(root, claude_session_id) {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        if let Some((name, input, result)) = find_tool(&text, tool_id) {
            return Ok(shape(&name, &input, result));
        }
    }
    Err(AppError::not_found(format!(
        "tool step {tool_id} not found in the transcript"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_jsonl_and_shapes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("-tmp-x");
        std::fs::create_dir_all(&p).unwrap();
        let lines = [
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"echo hi","description":"say"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"hi","is_error":false}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"Edit","input":{"file_path":"/a.rs","old_string":"a","new_string":"TOKEN=xxxxxxxxxxxx"}}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t3","name":"mcp__tting-task-manager__get_item","input":{"ref":"A"}}]}}"#,
        ];
        std::fs::write(p.join("sess-1.jsonl"), lines.join("\n")).unwrap();
        let c = trace(dir.path(), "sess-1", "t1").unwrap();
        assert_eq!(c["kind"], "command");
        assert_eq!(c["output"][0], "hi");
        let e = trace(dir.path(), "sess-1", "t2").unwrap();
        assert_eq!(e["kind"], "changes");
        assert_eq!(e["secret_masked"], true);
        let m = trace(dir.path(), "sess-1", "t3").unwrap();
        assert_eq!(m["kind"], "mcp");
        assert_eq!(m["tool"], "get_item");
        assert!(trace(dir.path(), "sess-1", "zz").is_err());
    }

    #[test]
    fn last_cost_is_the_record_of_the_cli_that_ended_last() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(last_cost(tmp.path(), "s1"), None);
        let dir = tmp.path().join("-Users-x");
        std::fs::create_dir_all(&dir).unwrap();
        let lines = [
            json!({"type": "cost-state", "totalCostUSD": 1.5}).to_string(),
            json!({"type": "cost-state", "totalCostUSD": 2.5}).to_string(),
            json!({"type": "user", "message": {"content": "\"cost-state\" 줄을 찾아 줘"}})
                .to_string(),
            r#"{"type":"cost-state","totalCost"#.to_string(),
        ];
        std::fs::write(dir.join("s1.jsonl"), lines.join("\n")).unwrap();
        assert_eq!(last_cost(tmp.path(), "s1").unwrap()["totalCostUSD"], 2.5);
    }

    #[test]
    fn caps_long_diffs() {
        let content: String = (0..1000).map(|i| format!("line {i}\n")).collect();
        let v = shape(
            "Write",
            &json!({"file_path": "/x", "content": content}),
            None,
        );
        assert_eq!(v["diff"].as_array().unwrap().len(), MAX_LINES);
        assert_eq!(v["truncated"], true);
    }
}
