//! 폰 · 웹이 부를 수 있는 명령. 이 표가 정본이고, 설계 문서의 목록과 같은지 시험이 본다.

pub(crate) const HELLO: &str = "remote.hello";
pub(crate) const WATCH: &str = "remote.watch";
pub(crate) const MESSAGES: &str = "chat.messages";

pub(crate) const READ: &[&str] = &[
    HELLO,
    "workspaces.list",
    "chat.rooms",
    "chat.room",
    MESSAGES,
    "app.my_turn",
    "runs.live",
    "runs.list",
];

pub(crate) const WRITE: &[&str] = &[
    WATCH,
    "chat.create",
    "chat.send",
    "chat.approve",
    "chat.stop",
    "app.capture",
    "runs.reply",
    "runs.accept",
    "runs.discard",
    "runs.stop",
];

pub(crate) fn methods() -> impl Iterator<Item = &'static str> {
    READ.iter().chain(WRITE).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 설계 문서 「명령 (tting-task-manager 의 허용 목록)」 표의 두 줄 그대로.
    const DOC: &str = "\
| 읽기 | `remote.hello` · `workspaces.list` · `chat.rooms` · `chat.room` · `chat.messages` · `app.my_turn` · `runs.live` · `runs.list` |
| 쓰기 | `remote.watch` · `chat.create` · `chat.send` · `chat.approve` · `chat.stop` · `app.capture` · `runs.reply` · `runs.accept` · `runs.discard` · `runs.stop` |";

    /// tting-task-manager 를 workspace 의 `main/tting-task-manager` 로 받았을 때 설계 문서가 있는 자리.
    const DOC_FILE: &str =
        "../../../../../../docs/main/tting-task-manager/20261218_remote/README.md";

    fn row(doc: &str, label: &str) -> Vec<String> {
        let head = format!("| {label} | ");
        let line = doc.lines().find_map(|l| l.strip_prefix(&head));
        let line = line.unwrap_or_else(|| panic!("the design doc has no {label} row"));
        line.split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect()
    }

    fn same_as(doc: &str) {
        assert_eq!(row(doc, "읽기"), READ);
        assert_eq!(row(doc, "쓰기"), WRITE);
    }

    #[test]
    fn the_table_is_the_list_in_the_design_doc() {
        same_as(DOC);
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(DOC_FILE);
        if let Ok(doc) = std::fs::read_to_string(file) {
            same_as(&doc);
        }
    }

    #[test]
    fn nothing_is_listed_twice() {
        let mut all: Vec<_> = methods().collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), READ.len() + WRITE.len());
    }
}
