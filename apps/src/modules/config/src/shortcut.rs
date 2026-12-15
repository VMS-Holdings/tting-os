//! 전역 단축키 글: `Alt+Space` · `Ctrl+Shift+K`. 화면과 데스크톱이 같은 글을 쓴다.

/// 적는 차례. `Cmd` 는 Windows · Linux 에서 Windows(Super) 키다.
const MODS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Cmd"];
const KEYS: [&str; 22] = [
    "Space",
    "Enter",
    "Tab",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Comma",
    "Period",
    "Slash",
    "Semicolon",
    "Quote",
    "BracketLeft",
    "BracketRight",
    "Backslash",
    "Minus",
    "Equal",
    "Backquote",
];

/// 정해진 차례로 고쳐 적는다. Ctrl · Alt · Cmd 없이 누르는 글자 키는 다른 앱의 입력을 막으므로 받지 않는다.
pub fn normalize_shortcut(text: &str) -> Option<String> {
    let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let key = parts.pop()?;
    if parts.iter().any(|p| !MODS.contains(p)) {
        return None;
    }
    let mods: Vec<&str> = MODS.into_iter().filter(|m| parts.contains(m)).collect();
    let f_key = key
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n) && key == format!("F{n}"));
    let one_char = key.len() == 1
        && key
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    let held = mods.iter().any(|m| *m != "Shift");
    if mods.len() != parts.len() || !(f_key || (held && (one_char || KEYS.contains(&key)))) {
        return None;
    }
    Some([mods, vec![key]].concat().join("+"))
}

#[cfg(test)]
mod tests {
    use super::normalize_shortcut as n;

    #[test]
    fn one_spelling_and_no_keys_that_break_typing() {
        assert_eq!(n("Alt+Space").as_deref(), Some("Alt+Space"));
        assert_eq!(n("Cmd + Shift+K").as_deref(), Some("Shift+Cmd+K"));
        assert_eq!(n("F5").as_deref(), Some("F5"));
        for bad in [
            "",
            "Space",
            "K",
            "Shift+K",
            "Alt",
            "Alt+",
            "Alt+Alt+K",
            "Alt+k",
            "Alt+F25",
            "Alt+F05",
            "Hyper+K",
            "Alt+Escape",
        ] {
            assert_eq!(n(bad), None, "{bad}");
        }
    }
}
