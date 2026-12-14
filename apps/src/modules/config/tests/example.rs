/// 레포의 config.example.yml 이 그대로 읽혀야 한다.
#[test]
fn example_config_parses() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../config.example.yml"
    ))
    .unwrap();
    let c = tting_os_config::parse(&text).unwrap();
    assert_eq!(c.language(), Some("en"));
    assert_eq!(c.me().unwrap().handle, "me");
    assert_eq!(c.default_vault(), Some("default"));
    assert_eq!(c.models.run_model(), "claude-opus-5-5");
    assert_eq!(c.kg.backend, "postgres");
    assert_eq!(c.db.mode, tting_os_config::DbMode::Embedded);
    assert_eq!(c.ports.app, 7990);
    assert_eq!(c.plugins.repo, "VMS-Holdings/tting-os-plugin");
    assert!(c.autostart());
    assert!(!c.outputs.enabled);
}

/// 비밀 칸이 없으니 db 비밀번호는 파일에서 읽히지 않는다.
#[test]
fn db_password_is_never_read_from_file() {
    let c = tting_os_config::parse("db:\n  mode: embedded\n  password: leaked\n").unwrap();
    assert!(c.db.password.is_empty());
}

#[test]
fn knowledge_and_watch_sections() {
    let c = tting_os_config::parse(
        "knowledge:\n  rerank: {enabled: true, top_k: 5}\n  vector: {bq_threshold: 7}\nwatch:\n  daily_model_cap: 3\nruns:\n  auto_triggers: true\n",
    )
    .unwrap();
    assert!(c.knowledge.rerank.enabled);
    assert_eq!(c.knowledge.rerank.top_k, 5);
    assert_eq!(c.knowledge.rerank.timeout_ms, 3000);
    assert_eq!(c.knowledge.vector.bq_threshold, Some(7));
    assert_eq!(c.watch.daily_model_cap, Some(3));
    assert!(c.runs.auto_triggers);
    assert!(!tting_os_config::parse("{}").unwrap().runs.auto_triggers);
    let d = tting_os_config::parse("{}").unwrap();
    assert!(!d.knowledge.rerank.enabled);
    assert_eq!(d.knowledge.community.min_size, 3);
    assert!(c.section("knowledge").is_none());
}
