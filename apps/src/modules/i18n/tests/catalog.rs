//! 문구 검사(pnpm i18n:check)를 Rust 쪽에서 한 번 더 한다: 7개 언어 · 같은 키 · 빈 값 없음 · 파싱 · 같은 자리표 · 복수 범주.
use tting_task_manager_i18n::{Catalog, Message, categories, supported};

#[test]
fn every_language_has_every_key() {
    let c = Catalog::embedded();
    let langs = supported();
    assert_eq!(langs.len(), 7);
    let base = c.keys("en");
    assert!(!base.is_empty());
    for lang in &langs {
        assert_eq!(c.keys(lang), base, "{lang}: key set differs from en");
        for k in &base {
            let v = c.raw(lang, k).unwrap();
            assert!(!v.trim().is_empty(), "{lang}: {k} is empty");
            let m = Message::parse(v).unwrap_or_else(|e| panic!("{lang}: {k}: {e}"));
            let en = Message::parse(c.raw("en", k).unwrap()).unwrap();
            assert_eq!(m.arg_names(), en.arg_names(), "{lang}: {k} placeholders");
            for set in m.plural_case_sets() {
                for need in categories(lang) {
                    if *need == "many" {
                        continue; // 큰 수 전용 범주는 없어도 other 로 간다
                    }
                    assert!(
                        set.iter().any(|s| s == need),
                        "{lang}: {k} missing plural '{need}'"
                    );
                }
            }
        }
    }
}
