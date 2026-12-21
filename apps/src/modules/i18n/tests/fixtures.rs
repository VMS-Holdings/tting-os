//! `locales/_fixtures.json` — 화면(intl-messageformat)과 같은 결과를 내는지 두 쪽이 같이 본다.
use serde::Deserialize;
use tting_task_manager_i18n::{Message, Vars};

#[derive(Deserialize)]
struct Case {
    lang: String,
    message: String,
    vars: Vars,
    expect: String,
}

#[test]
fn shared_fixtures() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../locales/_fixtures.json"
    ))
    .unwrap();
    let cases: Vec<Case> = serde_json::from_str(&text).unwrap();
    assert!(!cases.is_empty());
    for c in cases {
        let got = Message::parse(&c.message).unwrap().format(&c.lang, &c.vars);
        assert_eq!(got, c.expect, "{} / {}", c.lang, c.message);
    }
}
