//! `tting-task-manager usage-hook <에이전트>`: 에이전트의 hook 이 쓸 때마다 부른다. 앱이 꺼져 있어도 남도록 파일에 적고, 앱 서버가 읽어 간다.

use std::io::{Read, Write};
use std::path::Path;

use tting_task_manager_config::Paths;

const INPUT_LIMIT: u64 = 32 * 1024 * 1024;

/// 에이전트의 일을 막지 않게 어떤 경우에도 빈 답을 내고 끝난다.
pub(crate) fn run(paths: &Paths, agent: &str) {
    let mut input = Vec::new();
    let read = std::io::stdin().take(INPUT_LIMIT).read_to_end(&mut input);
    let lines = read.map(|_| tting_task_manager_skillhub::hook_lines(agent, &input));
    if let Err(e) = lines.and_then(|l| append(&paths.usage_dir(), agent, &l)) {
        eprintln!("tting-task-manager usage-hook: {e}");
    }
    println!("{{}}");
}

fn append(dir: &Path, agent: &str, lines: &[String]) -> std::io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    let month = chrono::Utc::now().format("%Y-%m");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(format!("{agent}-{month}.jsonl")))?;
    // 여러 hook 이 한꺼번에 적어도 줄이 섞이지 않게 한 번에 쓴다.
    file.write_all((lines.join("\n") + "\n").as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_one_line_per_use() {
        let home = tempfile::tempdir().unwrap();
        let input = br#"{"hook_event_name":"afterMCPExecution","tool_name":"list","mcp_server_name":"linear","result_json":"{}"}"#;
        for _ in 0..2 {
            append(
                home.path(),
                "cursor",
                &tting_task_manager_skillhub::hook_lines("cursor", input),
            )
            .unwrap();
        }
        append(
            home.path(),
            "other",
            &tting_task_manager_skillhub::hook_lines("other", input),
        )
        .unwrap();
        let files: Vec<_> = std::fs::read_dir(home.path()).unwrap().flatten().collect();
        assert_eq!(files.len(), 1);
        let text = std::fs::read_to_string(files[0].path()).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains(r#""name":"linear""#));
    }
}
