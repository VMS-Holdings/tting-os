use sha2::{Digest, Sha256};

pub fn sha256_hex(bytes: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(bytes.as_ref()))
}

/// 임베딩 직렬화 텍스트 해시 (`sha256(text)[:24]`).
pub fn embed_text_hash(text: &str) -> String {
    sha256_hex(text)[..24].to_string()
}

/// 영구 불투명 ID `unv:<type>:<sha256(seed)[:12]>`.
pub fn urn_id(class: &str, seed: &str) -> String {
    format!("unv:{class}:{}", &sha256_hex(seed)[..12])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urn_is_deterministic() {
        assert_eq!(urn_id("decision", "x"), urn_id("decision", "x"));
        assert!(urn_id("decision", "x").starts_with("unv:decision:"));
        assert_eq!(urn_id("fact", "y").len(), "unv:fact:".len() + 12);
    }
}
