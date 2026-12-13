//! HTTP `Range: bytes=...` (단일 범위) — 206 / 416 판정.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteRange {
    /// 범위 없음·문법 오류 → 전체 200
    Full,
    /// 포함 구간 [start, end]
    Part(u64, u64),
    /// 416
    Unsatisfiable,
}

pub fn parse(header: Option<&str>, len: u64) -> ByteRange {
    let Some(h) = header.map(str::trim) else {
        return ByteRange::Full;
    };
    let Some(spec) = h.strip_prefix("bytes=") else {
        return ByteRange::Full;
    };
    // 여러 구간은 지원하지 않는다 → 전체
    if spec.contains(',') {
        return ByteRange::Full;
    }
    let Some((a, b)) = spec.trim().split_once('-') else {
        return ByteRange::Full;
    };
    let (a, b) = (a.trim(), b.trim());
    let num = |s: &str| -> Option<u64> {
        if !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()) {
            s.parse().ok()
        } else {
            None
        }
    };
    match (a.is_empty(), b.is_empty()) {
        // -suffix
        (true, false) => {
            let Some(n) = num(b) else {
                return ByteRange::Full;
            };
            if n == 0 || len == 0 {
                return ByteRange::Unsatisfiable;
            }
            ByteRange::Part(len.saturating_sub(n), len - 1)
        }
        // start-
        (false, true) => {
            let Some(s) = num(a) else {
                return ByteRange::Full;
            };
            if s >= len {
                ByteRange::Unsatisfiable
            } else {
                ByteRange::Part(s, len - 1)
            }
        }
        // start-end
        (false, false) => {
            let (Some(s), Some(e)) = (num(a), num(b)) else {
                return ByteRange::Full;
            };
            if e < s {
                return ByteRange::Full;
            }
            if s >= len {
                ByteRange::Unsatisfiable
            } else {
                ByteRange::Part(s, e.min(len - 1))
            }
        }
        (true, true) => ByteRange::Full,
    }
}

/// 의존성 없는 base64 디코더 (페이지 `body_base64`).
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    }
    let clean: Vec<u8> = s
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
        .collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        match chunk.len() {
            4 => out.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8]),
            3 => out.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8]),
            2 => out.push((n >> 16) as u8),
            _ => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn cases() {
        assert_eq!(parse(None, 100), ByteRange::Full);
        assert_eq!(parse(Some("bytes=0-9"), 100), ByteRange::Part(0, 9));
        assert_eq!(parse(Some("bytes=90-"), 100), ByteRange::Part(90, 99));
        assert_eq!(parse(Some("bytes=-10"), 100), ByteRange::Part(90, 99));
        assert_eq!(parse(Some("bytes=-500"), 100), ByteRange::Part(0, 99));
        assert_eq!(parse(Some("bytes=50-500"), 100), ByteRange::Part(50, 99));
        assert_eq!(parse(Some("bytes=100-"), 100), ByteRange::Unsatisfiable);
        assert_eq!(parse(Some("bytes=-0"), 100), ByteRange::Unsatisfiable);
        assert_eq!(parse(Some("bytes=9-1"), 100), ByteRange::Full);
        assert_eq!(parse(Some("items=0-1"), 100), ByteRange::Full);
        assert_eq!(parse(Some("bytes=0-1,5-6"), 100), ByteRange::Full);
        assert_eq!(parse(Some("bytes=0-"), 0), ByteRange::Unsatisfiable);
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
    }

    proptest! {
        // 206 구간은 언제나 파일 안이고 비어 있지 않다.
        #[test]
        fn part_in_bounds(h in "bytes=[0-9]{0,4}-[0-9]{0,4}", len in 0u64..5000) {
            match parse(Some(&h), len) {
                ByteRange::Part(s, e) => { prop_assert!(s <= e); prop_assert!(e < len); }
                ByteRange::Unsatisfiable | ByteRange::Full => {}
            }
        }

        // 아무 문자열이나 넣어도 패닉하지 않는다.
        #[test]
        fn never_panics(h in ".{0,30}", len in 0u64..u64::MAX) {
            let _ = parse(Some(&h), len);
        }

        #[test]
        fn b64_roundtrip(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
            // 간단 인코더로 왕복 확인
            const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut s = String::new();
            for c in bytes.chunks(3) {
                let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
                for i in 0..=c.len() { s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char); }
            }
            prop_assert_eq!(base64_decode(&s).unwrap(), bytes);
        }
    }
}
