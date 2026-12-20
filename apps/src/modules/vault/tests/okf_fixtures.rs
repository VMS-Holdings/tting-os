//! OKF 검사 fixture — good vault 는 깨끗하고, bad/<규칙> 은 그 규칙 오류만 낸다.

use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use tting_task_manager_vault::okf::{self, check_vault};
use tting_task_manager_vault::{export_vaults, reindex};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 12).unwrap()
}

const HAND_MADE: [&str; 2] = ["missing_root_index", "index_mismatch"];

/// fixture 목차 재생성: `REGEN_FIXTURES=1 cargo test -p tting-task-manager-vault --test okf_fixtures regen`
#[test]
fn regen() {
    if std::env::var("REGEN_FIXTURES").ok().as_deref() != Some("1") {
        return;
    }
    let f = fixtures();
    for v in ["work", "home"] {
        reindex(&f.join("good"), v, None).unwrap();
    }
    okf::write_indexes(&f.join("warn"), "knowledge").unwrap();
    for e in std::fs::read_dir(f.join("bad")).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name == "missing_root_index" {
            continue;
        }
        okf::write_indexes(&e.path(), "knowledge").unwrap();
        if name == "index_mismatch" {
            let p = e.path().join("knowledge/index.md");
            let t = std::fs::read_to_string(&p).unwrap();
            std::fs::write(&p, format!("{t}* [손으로 더함](./x.md)\n")).unwrap();
        }
    }
}

#[test]
fn good_vaults_are_clean() {
    let root = fixtures().join("good");
    for v in ["work", "home"] {
        let r = check_vault(&root.join(v), v, today());
        assert!(r.ok, "{v}: {:#?}", r.errors);
        assert!(r.warnings.is_empty(), "{v}: {:#?}", r.warnings);
        assert!(r.files > 0);
    }
}

#[test]
fn each_bad_fixture_reports_its_rule() {
    let bad = fixtures().join("bad");
    let mut seen = 0;
    for e in std::fs::read_dir(&bad).unwrap().flatten() {
        let rule = e.file_name().to_string_lossy().to_string();
        let r = check_vault(&e.path(), &rule, today());
        assert!(!r.ok, "{rule}: 오류가 나야 한다");
        let rules: Vec<&str> = r.errors.iter().map(|i| i.rule).collect();
        assert!(
            rules.iter().all(|x| *x == rule),
            "{rule}: 다른 규칙 섞임 {:#?}",
            r.errors
        );
        seen += 1;
    }
    assert!(seen >= 19, "규칙 fixture 수 {seen}");
    let _ = HAND_MADE;
}

#[test]
fn warnings_fixture() {
    let r = check_vault(&fixtures().join("warn"), "warn", today());
    assert!(r.ok, "{:#?}", r.errors);
    let rules: Vec<&str> = r.warnings.iter().map(|i| i.rule).collect();
    for want in ["broken_link", "stale", "missing_title", "block_ref_suspect"] {
        assert!(rules.contains(&want), "경고 {want} 없음: {rules:?}");
    }
    let broken = r.warnings.iter().find(|w| w.rule == "broken_link").unwrap();
    assert!(broken.message.contains("옮겨진 듯"), "{}", broken.message);
}

#[test]
fn export_maps_okf_to_graph() {
    let ex = export_vaults(&fixtures().join("good"), &["work".into(), "home".into()]);
    let key = |k: &str| {
        ex.nodes
            .iter()
            .find(|n| n.key == k)
            .unwrap_or_else(|| panic!("노드 없음 {k}"))
    };
    let d = key("work/knowledge:ai-tting/cmdk-scope.md");
    assert_eq!(d.kind, "concept");
    assert_eq!(d.typ.as_deref(), Some("decision"));
    assert_eq!(d.urn_id.as_deref(), Some("unv:decision:a1b2c3d4e5f6"));
    assert_eq!(d.qualifiers["env"], "all");
    assert_eq!(d.fact_key.as_deref(), Some("ai-tting:cmdk.search_scope"));
    assert_eq!(
        d.path.as_deref(),
        Some("work/knowledge/ai-tting/cmdk-scope.md")
    );
    let has = |src: &str, dst: &str, kind: &str, rel: &str| {
        ex.edges
            .iter()
            .any(|e| e.src == src && e.dst == dst && e.kind == kind && e.rel == rel)
    };
    assert!(has(
        "work/knowledge:ai-tting/cmdk-scope.md",
        "work/knowledge:ai-tting/cmdk-scope-old.md",
        "rel",
        "supersedes"
    ));
    assert!(has(
        "work/knowledge:ai-tting/cmdk-scope.md",
        "work/knowledge:ai-tting/search-env-prod.md",
        "rel",
        "applies_to"
    ));
    assert!(has(
        "work/knowledge:ai-tting/cmdk-scope.md",
        "work/knowledge:ops/deploy-rule.md",
        "ref",
        ""
    ));
    assert!(has(
        "work/knowledge:ai-tting/cmdk-scope.md",
        "url:https://linear.app/x/issue/ADSDATA-816",
        "source",
        "linear-816"
    ));
    assert!(has(
        "work/knowledge:ai-tting/cmdk-scope.md",
        "tag:search",
        "tag",
        ""
    ));
    assert!(has(
        "work/knowledge:index.md",
        "work/knowledge:ai-tting/index.md",
        "contains",
        ""
    ));
    assert!(has(
        "work/knowledge:ai-tting/index.md",
        "work/knowledge:ai-tting/cmdk-scope.md",
        "contains",
        ""
    ));
    assert!(has(
        "work/knowledge:work/task-a.md",
        "work/knowledge:work/task-b.md",
        "rel",
        "same_work_as"
    ));
    assert!(ex.bundles.iter().any(|b| b.name == "home/knowledge"));
    assert_eq!(key("work/knowledge:log.md").kind, "log");
    // 결정적
    assert_eq!(
        ex.digest(),
        export_vaults(&fixtures().join("good"), &["work".into(), "home".into()]).digest()
    );

    // 번들 안 깨진 링크 → placeholder
    let w = export_vaults(&fixtures(), &["warn".into()]);
    assert!(
        w.nodes
            .iter()
            .any(|n| n.kind == "placeholder" && n.key == "warn/knowledge:b.md")
    );
}
