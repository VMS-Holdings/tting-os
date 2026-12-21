//! 외부 쓰기 경계: outputs 밖의 코드는 Slack·Linear·Notion·GitHub 이슈 쓰기 엔드포인트를 직접 부르지 않는다.
//! 예외: Run 코드 작업의 GitHub 브랜치/PR (`src/modules/runs`).

use std::path::Path;

use regex::Regex;

/// (이름, 패턴, 예외 크레이트)
fn rules() -> Vec<(&'static str, Regex, &'static [&'static str])> {
    vec![
        ("Slack 쓰기 메서드", Regex::new(r"\b(chat\.(postMessage|postEphemeral|scheduleMessage|meMessage)|reactions\.(add|remove)|conversations\.(create|invite|archive|kick|setTopic|setPurpose)|files\.(upload|delete|completeUploadExternal)|pins\.add)\b|/chat\.(update|delete)\b").unwrap(), &[]),
        ("Linear mutation", Regex::new(r"\b(issueCreate|issueUpdate|issueDelete|issueArchive|commentCreate|commentUpdate|commentDelete|attachmentCreate|issueRelationCreate)\b").unwrap(), &[]),
        ("Notion 쓰기", Regex::new(r#"(?i)(\.patch\(|Method::PATCH|"PATCH").{0,200}api\.notion\.com|api\.notion\.com.{0,200}(\.patch\(|Method::PATCH|"PATCH")|v1/(pages|comments)"\s*\)?\s*\)?\s*\.post|\.post\([^)]*v1/(pages|comments)"#).unwrap(), &[]),
        ("GitHub 코멘트", Regex::new(r#"/(issues|pulls)/[^"]*/comments[^"]*"[^;]{0,120}\.post|\.post\([^)]*/(issues|pulls)/[^)]*comments"#).unwrap(), &["runs"]),
        ("메일 보내기", Regex::new(r#"/sendMail\b|"(send_message|create_draft|update_draft)"|\bSendError\b"#).unwrap(), &["mail"]),
        ("GitHub 이슈 만들기", Regex::new(r#"/issues"[^;]{0,120}\.post|\.post\([^)]*/issues"|\b(createIssue|addComment)\b"#).unwrap(), &[]),
        ("메신저 앱으로 보내기", Regex::new(r"\bax::press\b|\bKey::Return\b|\bSent::(Delivered|Uncertain)\b").unwrap(), &["platform", "kakaotalk", "teams"]),
    ]
}

fn sources(root: &Path) -> Vec<(String, std::path::PathBuf)> {
    let mut out = Vec::new();
    for base in ["src/modules", "src/apps"] {
        let dir = root.join(base);
        for e in walkdir::WalkDir::new(&dir).into_iter().flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("rs") {
                continue;
            }
            let s = p.to_string_lossy().replace('\\', "/");
            if s.contains("/target/") || s.contains("/node_modules/") {
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let name = rel.split('/').nth(2).unwrap_or_default().to_string();
            out.push((name, p.to_path_buf()));
        }
    }
    out
}

#[test]
fn only_outputs_writes_externally() {
    let root = tting_task_manager_testkit::repo_root();
    let mut bad = Vec::new();
    let files = sources(&root);
    assert!(files.len() > 20, "소스를 못 찾았습니다");
    for (krate, path) in files {
        if krate == "outputs" {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let flat = text.replace('\n', " ");
        for (name, re, except) in rules() {
            if except.contains(&krate.as_str()) {
                continue;
            }
            if let Some(m) = re.find(&flat) {
                bad.push(format!(
                    "{} — {name}: `{}`",
                    path.strip_prefix(&root).unwrap().display(),
                    m.as_str()
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "outputs 밖의 외부 쓰기:\n{}",
        bad.join("\n")
    );
}

#[test]
fn rules_catch_samples() {
    let r = rules();
    let hit = |i: usize, s: &str| r[i].1.is_match(s);
    assert!(hit(
        0,
        r#"client.post("https://slack.com/api/chat.postMessage")"#
    ));
    assert!(!hit(
        0,
        r#"client.get("https://slack.com/api/conversations.history")"#
    ));
    assert!(hit(6, "ax::press(pid, key)") && hit(6, "Ok(Sent::Delivered)"));
    // 앱 RPC 이름(chat.delete)은 Slack 호출이 아니다.
    assert!(!hit(0, r#"r.typed("chat.delete", f)"#));
    assert!(hit(0, r#"format!("{base}/chat.update")"#));
    assert!(hit(1, "mutation { commentCreate(input: $i) { success } }"));
    assert!(!hit(1, "query { issue(id: $id) { title } }"));
    assert!(hit(
        2,
        r#"c.patch(format!("https://api.notion.com/v1/blocks/{id}"))"#
    ));
    assert!(hit(2, r#"c.post("https://api.notion.com/v1/pages")"#));
    assert!(!hit(
        2,
        r#"c.post(format!("https://api.notion.com/v1/databases/{id}/query"))"#
    ));
    assert!(hit(4, r#"s.call("send_message", json!({}))"#));
    assert!(hit(4, r#"format!("{GRAPH_URL}/me/sendMail")"#));
    assert!(!hit(4, r#"s.call("search_threads", args)"#));
    assert!(hit(
        3,
        r#"c.post(format!("https://api.github.com/repos/{r}/issues/{n}/comments"))"#
    ));
    assert!(hit(
        5,
        r#"c.post(format!("{}/repos/{repo}/issues", github_api()))"#
    ));
    assert!(hit(
        5,
        "mutation { createIssue(input: $i) { issue { url } } }"
    ));
    assert!(!hit(
        5,
        r#"c.get(format!("{}/repos/{repo}/issues", github_api()))"#
    ));
}
