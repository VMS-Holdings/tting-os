//! 배치 자동 분할. `{ items, chars }` 를 넘는 입력은 청크로 나눠 여러 번 부른다.

use tting_os_config::BatchLimit;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    /// 원래 목록에서의 인덱스.
    pub indices: Vec<usize>,
}

/// 항목 수·글자 수 한도를 넘지 않게 순서대로 나눈다. 한도보다 큰 항목 하나는 혼자 한 청크.
pub fn split_batches(sizes: &[usize], limit: BatchLimit) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    let mut chars = 0usize;
    for (i, &n) in sizes.iter().enumerate() {
        if !cur.is_empty() && (cur.len() >= limit.items || chars + n > limit.chars) {
            out.push(Chunk {
                indices: std::mem::take(&mut cur),
            });
            chars = 0;
        }
        cur.push(i);
        chars += n;
    }
    if !cur.is_empty() {
        out.push(Chunk { indices: cur });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_both_limits_and_order() {
        let lim = BatchLimit {
            items: 3,
            chars: 100,
        };
        let chunks = split_batches(&[10, 10, 10, 10, 90, 200, 5], lim);
        let flat: Vec<usize> = chunks.iter().flat_map(|c| c.indices.clone()).collect();
        assert_eq!(flat, (0..7).collect::<Vec<_>>());
        for c in &chunks {
            assert!(c.indices.len() <= 3);
        }
        // 200 짜리는 혼자
        assert!(chunks.iter().any(|c| c.indices == vec![5]));
    }
}
