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

/// 글자와 숫자만 소문자로. 띄어쓰기 · 문장부호 · 줄바꿈 차이를 넘어 견주려고 쓴다.
fn letters(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// 인용문이 원문에 그대로 있는가. 띄어쓰기 · 문장부호 · 대소문자 차이는 넘어가고,
/// `...` · `…` 로 줄인 인용은 조각마다 차례로 찾는다. 빈 인용은 없는 것으로 본다.
pub fn quoted_in(quote: &str, source: &str) -> bool {
    let source = letters(source);
    let mut from = 0;
    let mut pieces = 0;
    for piece in quote.split("...").flat_map(|p| p.split('…')).map(letters) {
        if piece.is_empty() {
            continue;
        }
        match source[from..].find(&piece) {
            Some(at) => from += at + piece.len(),
            None => return false,
        }
        pieces += 1;
    }
    pieces > 0
}

/// JSON 값 안의 글을 모두 줄바꿈으로 이어 붙인다 (키는 빼고). 모델에게 보여 준 원문을 인용문과 견줄 때 쓴다.
pub fn strings_of(v: &serde_json::Value) -> String {
    fn walk(v: &serde_json::Value, out: &mut String) {
        match v {
            serde_json::Value::String(s) => {
                out.push_str(s);
                out.push('\n');
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            serde_json::Value::Object(o) => o.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = String::new();
    walk(v, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quote_is_found_whatever_the_spacing_and_marks() {
        let source = "마감을 D+1 에서 D+2 로 옮겼다.\n정정 요청이 \"D+1\" 에 몰려서다 — Alex";
        assert!(quoted_in("마감을 D+1에서 D+2로 옮겼다", source));
        assert!(quoted_in(
            "마감을 D+1 에서 … 정정 요청이 'D+1' 에 몰려서다",
            source
        ));
        assert!(quoted_in("정정 요청이 ... ALEX", source));
        // 원문에 없는 말, 순서가 뒤집힌 조각, 빈 인용
        assert!(!quoted_in("마감을 D+3 으로 옮겼다", source));
        assert!(!quoted_in("정정 요청이 … 마감을", source));
        assert!(!quoted_in(" … ", source) && !quoted_in("", source));
    }

    #[test]
    fn strings_of_joins_every_text_but_no_key() {
        let v =
            serde_json::json!({"title": "청구 마감", "body": ["D+2", {"note": "옮겼다"}], "n": 3});
        assert_eq!(strings_of(&v), "청구 마감\nD+2\n옮겼다\n");
    }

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
