//! 메시지 앱이 본문을 담는 `attributedBody`. 옛 `NSArchiver` 형식(typedstream)이라 글자 부분만 꺼낸다.

/// 글자 앞의 형식 표시: 문자열 하나(`+`)가 이어진다.
const STRING: [u8; 3] = [0x84, 0x01, b'+'];

fn find(all: &[u8], part: &[u8]) -> Option<usize> {
    all.windows(part.len()).position(|w| w == part)
}

/// 길이는 한 바이트고, 길면 `0x81` 뒤 두 바이트, 더 길면 `0x82` 뒤 네 바이트다.
fn length(b: &[u8]) -> Option<(usize, &[u8])> {
    match b.split_first()? {
        (0x81, r) => Some((
            u16::from_le_bytes(r.get(..2)?.try_into().ok()?).into(),
            &r[2..],
        )),
        (0x82, r) => Some((
            u32::from_le_bytes(r.get(..4)?.try_into().ok()?) as usize,
            &r[4..],
        )),
        (n, r) if *n < 0x80 => Some((usize::from(*n), r)),
        _ => None,
    }
}

pub fn text(data: &[u8]) -> Option<String> {
    let rest = &data[find(data, b"NSString")?..];
    let (n, rest) = length(&rest[find(rest, &STRING)? + STRING.len()..])?;
    Some(String::from_utf8_lossy(rest.get(..n)?).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    /// macOS 의 `NSArchiver` 가 만든 것 그대로.
    fn archived(s: &str) -> Option<String> {
        text(&base64::engine::general_purpose::STANDARD.decode(s).unwrap())
    }

    #[test]
    fn reads_what_macos_archived() {
        assert_eq!(archived(SHORT).as_deref(), Some("점심 먹자 🍜"));
        assert_eq!(archived(MUTABLE).as_deref(), Some("See you at 3"));
        assert_eq!(archived(LONG), Some("가나다라".repeat(60)));
        assert_eq!(archived(ATTACHMENT).as_deref(), Some("\u{fffc}photo below"));
        assert_eq!(archived(QUOTED).as_deref(), Some("NSString +abc"));
    }

    #[test]
    fn broken_data_has_no_text() {
        for d in [
            &b""[..],
            b"NSString",
            b"NSString\x84\x01+",
            b"NSString\x84\x01+\x05ab",
        ] {
            assert_eq!(text(d), None);
        }
    }

    const SHORT: &str = "BAtzdHJlYW10eXBlZIHoA4QBQISEhBJOU0F0dHJpYnV0ZWRTdHJpbmcAhIQITlNPYmplY3QAhZKEhIQITlNTdHJpbmcBlIQBKxLsoJDsi6wg66i57J6QIPCfjZyGhAJpSQEIkoSEhAxOU0RpY3Rpb25hcnkAlIQBaQGShJaWHV9fa0lNTWVzc2FnZVBhcnRBdHRyaWJ1dGVOYW1lhpKEhIQITlNOdW1iZXIAhIQHTlNWYWx1ZQCUhAEqhJmZAIaGhg==";
    const MUTABLE: &str = "BAtzdHJlYW10eXBlZIHoA4QBQISEhBlOU011dGFibGVBdHRyaWJ1dGVkU3RyaW5nAISEEk5TQXR0cmlidXRlZFN0cmluZwCEhAhOU09iamVjdACFkoSEhA9OU011dGFibGVTdHJpbmcBhIQITlNTdHJpbmcBlYQBKwxTZWUgeW91IGF0IDOGhAJpSQEMkoSEhAxOU0RpY3Rpb25hcnkAlYQBaQGShJiYHV9fa0lNTWVzc2FnZVBhcnRBdHRyaWJ1dGVOYW1lhpKEhIQITlNOdW1iZXIAhIQHTlNWYWx1ZQCVhAEqhJubAIaGhg==";
    const LONG: &str = "BAtzdHJlYW10eXBlZIHoA4QBQISEhBJOU0F0dHJpYnV0ZWRTdHJpbmcAhIQITlNPYmplY3QAhZKEhIQITlNTdHJpbmcBlIQBK4HQAuqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvOqwgOuCmOuLpOudvIaEAmlJAYHwAJKEhIQMTlNEaWN0aW9uYXJ5AJSEAWkBkoSWlh1fX2tJTU1lc3NhZ2VQYXJ0QXR0cmlidXRlTmFtZYaShISECE5TTnVtYmVyAISEB05TVmFsdWUAlIQBKoSZmQCGhoY=";
    const ATTACHMENT: &str = "BAtzdHJlYW10eXBlZIHoA4QBQISEhBlOU011dGFibGVBdHRyaWJ1dGVkU3RyaW5nAISEEk5TQXR0cmlidXRlZFN0cmluZwCEhAhOU09iamVjdACFkoSEhA9OU011dGFibGVTdHJpbmcBhIQITlNTdHJpbmcBlYQBKw7vv7xwaG90byBiZWxvd4aEAmlJAQGShISEDE5TRGljdGlvbmFyeQCVhAFpApKEmJgiX19rSU1GaWxlVHJhbnNmZXJHVUlEQXR0cmlidXRlTmFtZYaShJiYBmF0XzBfWIaShJiYHV9fa0lNTWVzc2FnZVBhcnRBdHRyaWJ1dGVOYW1lhpKEhIQITlNOdW1iZXIAhIQHTlNWYWx1ZQCVhAEqhJubAIaGmQILkoSamwGSnZKehoY=";
    const QUOTED: &str = "BAtzdHJlYW10eXBlZIHoA4QBQISEhBJOU0F0dHJpYnV0ZWRTdHJpbmcAhIQITlNPYmplY3QAhZKEhIQITlNTdHJpbmcBlIQBKw1OU1N0cmluZyArYWJjhoQCaUkBDZKEhIQMTlNEaWN0aW9uYXJ5AJSEAWkBkoSWlh1fX2tJTU1lc3NhZ2VQYXJ0QXR0cmlidXRlTmFtZYaShISECE5TTnVtYmVyAISEB05TVmFsdWUAlIQBKoSZmQCGhoY=";
}
