pub fn new_id() -> String {
    ulid::Ulid::new().to_string()
}

/// UUIDv7. 시각 자리가 같은 ULID 에 버전 · 변형 비트만 덮는다.
pub fn new_uuid() -> String {
    let n = ulid::Ulid::new().0 & !(0xF << 76) & !(0x3 << 62) | (0x7 << 76) | (0x2 << 62);
    let h = format!("{n:032x}");
    [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join("-")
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
    fn uuids_are_version_7() {
        let id = super::new_uuid();
        let parts: Vec<&str> = id.split('-').collect();
        let sizes: Vec<usize> = parts.iter().map(|p| p.len()).collect();
        assert_eq!(sizes, [8, 4, 4, 4, 12], "{id}");
        assert!(parts[2].starts_with('7') && parts[3].starts_with(['8', '9', 'a', 'b']));
        let ms = u128::from_str_radix(&id.replace('-', "")[..12], 16).unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        assert!(now.unwrap().as_millis().abs_diff(ms) < 60_000);
        assert_ne!(id, super::new_uuid());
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
