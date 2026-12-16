pub fn new_id() -> String {
    ulid::Ulid::new().to_string()
}

/// [`new_id`] 모양인지.
pub fn is_id(s: &str) -> bool {
    s.len() == 26 && ulid::Ulid::from_string(s).is_ok_and(|u| u.to_string() == s)
}

/// 해시(hex) 앞 128비트로 만든 id. 같은 해시면 늘 같다.
pub fn id_from_hash(hex: &str) -> String {
    ulid::Ulid(u128::from_str_radix(&hex[..32], 16).unwrap_or_default()).to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn hash_ids_look_like_ids() {
        let id = super::id_from_hash(&crate::hash::sha256_hex("a"));
        assert!(super::is_id(&id), "{id}");
        assert_eq!(id, super::id_from_hash(&crate::hash::sha256_hex("a")));
        assert!(!super::is_id("jira:OPS-12") && !super::is_id(&id.to_lowercase()));
    }

    #[test]
    fn ids_are_unique_and_sortable() {
        let a = super::new_id();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let b = super::new_id();
        assert_ne!(a, b);
        assert!(a < b);
        assert_eq!(a.len(), 26);
    }
}
