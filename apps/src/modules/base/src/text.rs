/// 글자 수(`char`) 기준으로 자르고 잘렸으면 `…` 를 붙인다.
pub fn clip(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        None => s.to_string(),
        Some((end, _)) => format!("{}…", &s[..end]),
    }
}

/// 공백 · 줄바꿈을 한 칸으로 펴서 [`clip`] 한다.
pub fn clip_line(s: &str, max: usize) -> String {
    clip(&s.split_whitespace().collect::<Vec<_>>().join(" "), max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_by_chars() {
        assert_eq!(clip("가나다", 3), "가나다");
        assert_eq!(clip("가나다라", 2), "가나…");
        assert_eq!(clip("", 0), "");
    }

    #[test]
    fn clip_line_flattens_whitespace() {
        assert_eq!(clip_line(" a\n\tb  c ", 10), "a b c");
        assert_eq!(clip_line("가 나\n다라", 3), "가 나…");
    }
}
