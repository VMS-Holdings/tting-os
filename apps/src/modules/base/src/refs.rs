use crate::{AppError, AppResult};

/// 할 일 참조 문자열. `#<id>` 또는 맨 id 를 받아 id 만 돌려준다.
pub fn parse_ref(r: &str) -> AppResult<String> {
    let s = r.trim().trim_start_matches('#');
    if s.is_empty()
        || !s
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::invalid(format!("invalid reference: {r}")).keyed(
            "server.error.invalid_ref",
            "ref",
            r,
        ));
    }
    Ok(s.to_string())
}

pub fn to_ref(id: &str) -> String {
    format!("#{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let id = "01JABCDEF";
        assert_eq!(parse_ref(&to_ref(id)).unwrap(), id);
        assert_eq!(parse_ref(id).unwrap(), id);
        assert!(parse_ref("#").is_err());
        assert!(parse_ref("a b").is_err());
    }
}
