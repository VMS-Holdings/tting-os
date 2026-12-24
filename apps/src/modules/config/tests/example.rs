/// 레포의 config.example.yml 이 그대로 읽혀야 한다.
#[test]
fn example_config_parses() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../config.example.yml"
    ))
    .unwrap();
    let c = tting_task_manager_config::parse(&text).unwrap();
    assert_eq!(c.language(), Some("en"));
    assert_eq!(c.me().unwrap().handle, "me");
    assert_eq!(c.default_vault(), Some("default"));
    assert_eq!(c.models.run_model(), "claude-opus-5-5");
    assert_eq!(c.ports.app, 7990);
    assert_eq!(c.plugins.repo, "VMS-Holdings/tting-task-manager-plugin");
    assert!(c.autostart());
    assert!(!c.outputs.enabled);
}

#[test]
fn knowledge_and_watch_sections() {
    let c = tting_task_manager_config::parse(
        "knowledge:\n  rerank: {enabled: true, top_k: 5}\n  vector: {bq_threshold: 7}\nwatch:\n  daily_model_cap: 3\nruns:\n  auto_triggers: true\n",
    )
    .unwrap();
    assert!(c.knowledge.rerank.enabled);
    assert_eq!(c.knowledge.rerank.top_k, 5);
    assert_eq!(c.knowledge.rerank.timeout_ms, 3000);
    assert_eq!(c.knowledge.vector.bq_threshold, Some(7));
    assert_eq!(c.watch.daily_model_cap, Some(3));
    assert!(c.runs.auto_triggers);
    assert!(
        !tting_task_manager_config::parse("{}")
            .unwrap()
            .runs
            .auto_triggers
    );
    let d = tting_task_manager_config::parse("{}").unwrap();
    assert!(!d.knowledge.rerank.enabled);
    assert_eq!(d.knowledge.community.min_size, 3);
    assert!(c.section("knowledge").is_none());
}

/// `tting` 칸이 없던 설정도 종류마다의 기본값으로 읽는다.
#[test]
fn notices_written_before_tting_keep_the_defaults() {
    use tting_task_manager_config::NOTICE_KINDS;
    let sends = |yml: &str| {
        let n = tting_task_manager_config::parse(yml).unwrap().notifications;
        assert!(!n.tting_text);
        NOTICE_KINDS.map(|k| n.of(k).tting)
    };
    let only_result = NOTICE_KINDS.map(|k| k == "result");
    assert_eq!(sends("{}"), only_result);
    assert_eq!(
        sends(
            "notifications:\n  approval: { app: true, os: true }\n  result: { app: true, os: false }\n  mail: { app: true, os: false }\n"
        ),
        only_result
    );
    let n = tting_task_manager_config::parse("notifications:\n  result: { os: false }\n")
        .unwrap()
        .notifications;
    assert_eq!((n.result.app, n.result.os), (true, false));
    assert!(n.tting.app && n.tting.os);
    let off = "notifications:\n  result: { app: true, os: true, tting: false }\n";
    assert_eq!(sends(off), NOTICE_KINDS.map(|_| false));
}

#[test]
fn plugin_keys_it_does_not_know_are_kept_and_ignored() {
    let c = tting_task_manager_config::parse(
        "plugins:\n  channel: beta\n  auto_update: false\n  hello: {greeting: Hi}\n",
    )
    .unwrap();
    assert_eq!(c.plugins.channel, "beta");
    assert_eq!(c.plugins.sections["hello"]["greeting"], "Hi");
}
