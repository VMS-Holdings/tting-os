//! 만듦새 규칙 검사. 통과한 항목의 비율이 점수다.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::folder::Doc;

pub(crate) const CHECK_IDS: [&str; 7] = [
    "frontmatter",
    "name_matches",
    "description_length",
    "description_when",
    "body_present",
    "body_size",
    "links_resolve",
];
const DESCRIPTION_CHARS: std::ops::RangeInclusive<usize> = 40..=1024;
const BODY_MIN_CHARS: usize = 200;
const BODY_MAX_LINES: usize = 500;
/// 설명이 언제 쓰는지를 말할 때 흔히 드는 말.
const WHEN_WORDS: [&str; 12] = [
    "when",
    "use this",
    "use for",
    "use it",
    "trigger",
    "whenever",
    "before",
    "after",
    "때",
    "경우",
    "하려면",
    "요청",
];
const LINKED_FOLDERS: [&str; 4] = ["scripts/", "references/", "assets/", "./"];
/// 자리표 · 글롭이 든 경로는 실제 파일을 가리키지 않는다.
const NOT_A_PATH: [char; 9] = ['<', '>', '*', '{', '}', '$', '[', ']', '|'];

static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9-]{0,63}$").unwrap());
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)```.*?(```|\z)").unwrap());
static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\]\(\s*<?([^)\s>]+)").unwrap());
static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`\n]+)`").unwrap());

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub ok: bool,
    pub detail: Option<String>,
}

pub(crate) fn score(checks: &[Check]) -> u8 {
    let passed = checks.iter().filter(|c| c.ok).count();
    ((100.0 * passed as f64) / CHECK_IDS.len() as f64).round() as u8
}

/// 본문이 가리키는 상대 경로: 스킴 · `#` 없는 마크다운 링크와, 딸린 폴더로 시작하는 백틱 경로.
pub(crate) fn referenced(body: &str) -> Vec<String> {
    let text = FENCE.replace_all(body, "");
    let mut out: Vec<String> = Vec::new();
    let mut add = |raw: &str| {
        let path = raw.split(['#', '?']).next().unwrap_or_default();
        let path = path.trim_end_matches([',', '.', ';', ':']);
        let relative = !path.starts_with('/') && !path.contains(':');
        // `[표시](낱말)` 처럼 경로 모양이 아닌 것은 파일을 가리키는 링크가 아니다.
        let file_like = path.contains(['/', '.']) && !path.contains(NOT_A_PATH);
        if relative && file_like && !out.iter().any(|p| p == path) {
            out.push(path.to_string());
        }
    };
    for c in LINK.captures_iter(&text) {
        add(&c[1]);
    }
    for c in CODE.captures_iter(&text) {
        let first = c[1].split_whitespace().next().unwrap_or_default();
        if LINKED_FOLDERS.iter().any(|f| first.starts_with(f)) {
            add(first);
        }
    }
    out
}

/// `rel` 이 스킬 폴더 안에 실제로 있는가. `..` 로 폴더 밖을 가리키면 없는 것으로 본다.
pub(crate) fn inside(dir: &Path, rel: &str) -> bool {
    let (Ok(root), Ok(target)) = (
        std::fs::canonicalize(dir),
        std::fs::canonicalize(dir.join(rel)),
    ) else {
        return false;
    };
    target.starts_with(root)
}

pub(crate) fn check(folder: &str, doc: &Doc, exists: impl Fn(&str) -> bool) -> Vec<Check> {
    let name = doc.name.as_deref().unwrap_or_default();
    let description = doc.description.as_deref().unwrap_or_default();
    let missing: Vec<&str> = [("name", name), ("description", description)]
        .iter()
        .filter(|(_, v)| v.is_empty())
        .map(|(k, _)| *k)
        .collect();
    let name_ok = name == folder && NAME.is_match(name);
    let described = description.chars().count();
    let lowered = description.to_lowercase();
    let body_chars = doc.body.chars().filter(|c| !c.is_whitespace()).count();
    let lines = doc.body.lines().count();
    let broken = referenced(&doc.body).into_iter().find(|p| !exists(p));
    let results = [
        (
            missing.is_empty(),
            (!missing.is_empty()).then(|| format!("missing: {}", missing.join(", "))),
        ),
        (
            name_ok,
            match name {
                _ if name_ok || name.is_empty() => None,
                _ if name == folder => Some(format!("name: {name}")),
                _ => Some(format!("name: {name}, folder: {folder}")),
            },
        ),
        (
            DESCRIPTION_CHARS.contains(&described),
            Some(format!("{described} chars")),
        ),
        (WHEN_WORDS.iter().any(|w| lowered.contains(w)), None),
        (
            body_chars >= BODY_MIN_CHARS,
            Some(format!("{body_chars} chars")),
        ),
        (lines <= BODY_MAX_LINES, Some(format!("{lines} lines"))),
        (broken.is_none(), broken),
    ];
    CHECK_IDS
        .into_iter()
        .zip(results)
        .map(|(id, (ok, detail))| Check { id, ok, detail })
        .collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn doc(name: &str, description: &str, body: &str) -> Doc {
        Doc {
            name: (!name.is_empty()).then(|| name.to_string()),
            description: (!description.is_empty()).then(|| description.to_string()),
            body: body.to_string(),
        }
    }

    fn result(checks: &[Check], id: &str) -> (bool, Option<String>) {
        let c = checks.iter().find(|c| c.id == id).unwrap();
        (c.ok, c.detail.clone())
    }

    const GOOD: &str = "Fills PDF forms from a data file. Use when the user asks to fill a PDF.";

    #[test]
    fn a_well_made_skill_passes_everything() {
        let body = format!(
            "{}\nSee [guide](references/guide.md) and `scripts/fill.py`.",
            "do this. ".repeat(40)
        );
        let checks = check("pdf-fill", &doc("pdf-fill", GOOD, &body), |p| {
            ["references/guide.md", "scripts/fill.py"].contains(&p)
        });
        assert_eq!(checks.iter().map(|c| c.id).collect::<Vec<_>>(), CHECK_IDS);
        assert!(checks.iter().all(|c| c.ok), "{checks:?}");
        assert_eq!(score(&checks), 100);
    }

    #[test]
    fn frontmatter_and_name() {
        let none = check("x", &doc("", "", ""), |_| true);
        assert_eq!(
            result(&none, "frontmatter"),
            (false, Some("missing: name, description".into()))
        );
        assert_eq!(result(&none, "name_matches"), (false, None));
        let one = check("x", &doc("x", "", ""), |_| true);
        assert_eq!(
            result(&one, "frontmatter"),
            (false, Some("missing: description".into()))
        );
        assert_eq!(result(&one, "name_matches"), (true, None));
        let other = check("folder", &doc("other", GOOD, ""), |_| true);
        assert_eq!(
            result(&other, "name_matches"),
            (false, Some("name: other, folder: folder".into()))
        );
        for bad in ["Pdf", "pdf_fill", "-pdf", "pdf fill"] {
            let c = check(bad, &doc(bad, GOOD, ""), |_| true);
            assert_eq!(
                result(&c, "name_matches"),
                (false, Some(format!("name: {bad}")))
            );
        }
    }

    #[test]
    fn description_length_and_when() {
        let at = |n: usize| {
            result(
                &check("x", &doc("x", &"가".repeat(n), ""), |_| true),
                "description_length",
            )
        };
        assert_eq!(at(39), (false, Some("39 chars".into())));
        assert_eq!(at(40), (true, Some("40 chars".into())));
        assert!(at(1024).0);
        assert!(!at(1025).0);
        let when = |d: &str| result(&check("x", &doc("x", d, ""), |_| true), "description_when").0;
        assert!(when("WHEN the user uploads a file"));
        assert!(when("Triggers on spreadsheet requests"));
        assert!(when("PDF 를 채워 달라는 요청에 쓴다"));
        assert!(when("배포하려면 먼저 읽는다"));
        assert!(!when("Fills PDF forms."));
    }

    #[test]
    fn body_presence_and_size() {
        let body = |b: &str| check("x", &doc("x", GOOD, b), |_| true);
        assert_eq!(
            result(&body(&" a\n".repeat(199)), "body_present"),
            (false, Some("199 chars".into()))
        );
        assert!(result(&body(&"a ".repeat(200)), "body_present").0);
        assert_eq!(
            result(&body(&"l\n".repeat(500)), "body_size"),
            (true, Some("500 lines".into()))
        );
        assert_eq!(
            result(&body(&"l\n".repeat(501)), "body_size"),
            (false, Some("501 lines".into()))
        );
    }

    #[test]
    fn links_must_exist_inside_the_folder() {
        let body = "[a](references/a.md#top) [web](https://x.dev/a) [mail](mailto:a@b.c) [top](#top) [abs](/etc/x) [word](its)\n\
                    `scripts/run.py --flag` `./assets/logo.png` `scripts/<name>.py` `other/file.txt` `references/`\n\
                    ```sh\n[gone](missing.md) `scripts/never.py`\n```\n[b](<docs/b.md> \"title\")";
        assert_eq!(
            referenced(body),
            [
                "references/a.md",
                "docs/b.md",
                "scripts/run.py",
                "./assets/logo.png",
                "references/"
            ]
        );
        let ok = check("x", &doc("x", GOOD, body), |_| true);
        assert_eq!(result(&ok, "links_resolve"), (true, None));
        let broken = check("x", &doc("x", GOOD, body), |p| p != "scripts/run.py");
        assert_eq!(
            result(&broken, "links_resolve"),
            (false, Some("scripts/run.py".into()))
        );
        assert_eq!(
            result(
                &check("x", &doc("x", GOOD, "no links"), |_| false),
                "links_resolve"
            ),
            (true, None)
        );
    }

    #[test]
    fn links_outside_the_folder_do_not_count_as_present() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("skill");
        std::fs::create_dir_all(dir.join("references")).unwrap();
        std::fs::write(dir.join("references/a.md"), "a").unwrap();
        std::fs::write(tmp.path().join("secret.txt"), "s").unwrap();
        assert!(inside(&dir, "references/a.md"));
        assert!(inside(&dir, "references/"));
        assert!(!inside(&dir, "references/missing.md"));
        assert!(!inside(&dir, "../secret.txt"));
    }

    proptest! {
        #[test]
        fn score_is_the_share_of_passed_checks(name in "[a-zA-Z0-9 _-]{0,70}", description in ".{0,1100}", body in "(.|\n){0,400}") {
            let checks = check(&name, &doc(&name, &description, &body), |_| false);
            prop_assert_eq!(checks.len(), CHECK_IDS.len());
            let passed = checks.iter().filter(|c| c.ok).count();
            let s = score(&checks);
            prop_assert!(s <= 100);
            prop_assert_eq!(s == 100, passed == CHECK_IDS.len());
            prop_assert_eq!(s == 0, passed == 0);
            let length = checks.iter().find(|c| c.id == "description_length").unwrap();
            prop_assert_eq!(length.ok, (40..=1024).contains(&description.chars().count()));
        }

        #[test]
        fn valid_names_match_their_folder(name in "[a-z0-9][a-z0-9-]{0,63}") {
            let checks = check(&name, &doc(&name, GOOD, ""), |_| true);
            prop_assert!(checks.iter().find(|c| c.id == "name_matches").unwrap().ok);
        }
    }
}
