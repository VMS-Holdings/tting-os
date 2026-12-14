//! pg_trgm 의 `similarity` · `word_similarity` 와 같은 방식의 3-gram 유사도. 짧은 제목끼리 견줄 때 쓴다.

use std::collections::HashSet;

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn word_trigrams(word: &str) -> Vec<String> {
    let padded: Vec<char> = format!("  {word} ").chars().collect();
    padded.windows(3).map(|w| w.iter().collect()).collect()
}

fn trigrams(s: &str) -> HashSet<String> {
    words(s).iter().flat_map(|w| word_trigrams(w)).collect()
}

pub fn similarity(a: &str, b: &str) -> f64 {
    let (x, y) = (trigrams(a), trigrams(b));
    if x.is_empty() || y.is_empty() {
        return 0.0;
    }
    let inter = x.intersection(&y).count() as f64;
    inter / ((x.len() + y.len()) as f64 - inter)
}

/// `q` 의 3-gram 과 `text` 의 3-gram 을 순서대로 늘어놓은 것 중 이어진 한 구간이 가장 잘 맞을 때의 값.
pub fn word_similarity(q: &str, text: &str) -> f64 {
    let qs = trigrams(q);
    if qs.is_empty() {
        return 0.0;
    }
    let ordered: Vec<String> = words(text).iter().flat_map(|w| word_trigrams(w)).collect();
    let mut best = 0f64;
    for i in 0..ordered.len() {
        let mut span: HashSet<&str> = HashSet::new();
        let (mut inter, mut extra) = (0usize, 0usize);
        for t in &ordered[i..] {
            if span.insert(t) {
                if qs.contains(t) {
                    inter += 1;
                } else {
                    extra += 1;
                }
            }
            best = best.max(inter as f64 / (qs.len() + extra) as f64);
            if inter == qs.len() {
                break;
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_pg_trgm() {
        // pg_trgm 문서의 값: similarity('word','words') = 0.5714286, word_similarity('word', 'two words') = 0.8
        assert!((similarity("word", "words") - 4.0 / 7.0).abs() < 1e-6);
        assert!((word_similarity("word", "two words") - 0.8).abs() < 1e-6);
        assert_eq!(similarity("", "x"), 0.0);
        assert!((similarity("광고 캐시", "광고 캐시") - 1.0).abs() < 1e-9);
        assert!((word_similarity("캐시", "광고그룹 캐시 TTL") - 1.0).abs() < 1e-9);
    }
}
