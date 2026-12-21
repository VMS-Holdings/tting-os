use tting_task_manager_index::{Bucket, Doc, Filters, TextIndex};

fn doc(id: &str, bucket: Bucket, title: &str, body: &str, at: i64) -> Doc {
    Doc {
        id: id.into(),
        kind: "task".into(),
        bucket,
        title: title.into(),
        body: body.into(),
        lang: None,
        at,
    }
}

fn fixture() -> (tempfile::TempDir, TextIndex) {
    let dir = tempfile::tempdir().unwrap();
    let t = TextIndex::open(&dir.path().join("search")).unwrap();
    for d in [
        doc(
            "ko1",
            Bucket::Work,
            "검색 엔진 교체",
            "형태소 분석기로 한국어 문장을 검색했다. 엔비디아 젠슨황 발표도 정리.",
            10,
        ),
        doc(
            "ko2",
            Bucket::Chat,
            "점심 메뉴",
            "오늘은 비빔밥을 먹었다",
            20,
        ),
        doc(
            "ja1",
            Bucket::Knowledge,
            "空港の案内",
            "東京国際空港は羽田空港とも呼ばれる。",
            30,
        ),
        doc(
            "zh1",
            Bucket::Knowledge,
            "北京大学",
            "我们在北京大学学习中文分词。",
            40,
        ),
        doc(
            "en1",
            Bucket::Episode,
            "Searching documents",
            "The indexer searches outbox rows and rebuilds indexes.",
            50,
        ),
    ] {
        t.upsert(&d).unwrap();
    }
    t.commit().unwrap();
    (dir, t)
}

fn ids(t: &TextIndex, q: &str) -> Vec<String> {
    t.search(q, &Filters::default(), 10)
        .unwrap()
        .into_iter()
        .map(|h| h.id)
        .collect()
}

#[test]
fn korean_morphemes_match_inflected_forms() {
    let (_d, t) = fixture();
    assert_eq!(ids(&t, "검색").first().map(String::as_str), Some("ko1"));
    assert_eq!(
        ids(&t, "한국어 검색하기").first().map(String::as_str),
        Some("ko1")
    );
    assert!(!ids(&t, "비빔밥").contains(&"ko1".to_string()));
}

#[test]
fn unknown_proper_noun_found_by_bigrams() {
    let (_d, t) = fixture();
    assert_eq!(ids(&t, "젠슨황"), vec!["ko1"]);
}

#[test]
fn japanese_and_chinese() {
    let (_d, t) = fixture();
    assert_eq!(ids(&t, "羽田空港").first().map(String::as_str), Some("ja1"));
    assert_eq!(ids(&t, "空港").first().map(String::as_str), Some("ja1"));
    assert_eq!(ids(&t, "分词").first().map(String::as_str), Some("zh1"));
}

#[test]
fn english_stemming() {
    let (_d, t) = fixture();
    assert_eq!(ids(&t, "search"), vec!["en1"]);
    assert_eq!(ids(&t, "rebuild index"), vec!["en1"]);
}

#[test]
fn filters_and_ranks() {
    let (_d, t) = fixture();
    let f = Filters {
        buckets: vec![Bucket::Knowledge],
        ..Default::default()
    };
    let hits = t.search("空港 北京", &f, 10).unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits.iter().map(|h| h.rank).collect::<Vec<_>>(), vec![1, 2]);
    let f = Filters {
        since: Some(35),
        ..Default::default()
    };
    assert_eq!(
        t.search("空港 北京", &f, 10).unwrap()[0].id,
        "zh1".to_string()
    );
    let f = Filters {
        kinds: vec!["concept".into()],
        ..Default::default()
    };
    assert!(t.search("검색", &f, 10).unwrap().is_empty());
}

#[test]
fn upsert_replaces_and_delete_removes() {
    let (_d, t) = fixture();
    t.upsert(&doc("ko1", Bucket::Work, "회의록", "다음 주 일정", 11))
        .unwrap();
    t.delete("en1");
    t.commit().unwrap();
    assert!(ids(&t, "검색").is_empty());
    assert_eq!(ids(&t, "회의록"), vec!["ko1"]);
    assert!(ids(&t, "search").is_empty());
    assert_eq!(t.num_docs(), 4);
}
