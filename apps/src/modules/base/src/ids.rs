/// 새 ULID. items · runs · chat_sessions 등 모든 id 는 이것으로 만든다.
pub fn new_id() -> String {
    ulid::Ulid::new().to_string()
}

#[cfg(test)]
mod tests {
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
