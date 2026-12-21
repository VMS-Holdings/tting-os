//! 들어온 id → 이 컴퓨터의 id. tting-task-manager 가 만든 id(ULID)는 그대로, 남의 id 는 늘 같은 ULID 로 바꾼다.
//! 같은 항목이 이미 다른 id 로 있으면 그 짝을 `import_ids` 에 남겨, 나중에 들어온 레코드도 그것을 가리키게 한다.

use tting_task_manager_base::AppResult;
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_db::rusqlite::Connection;
use tting_task_manager_db::{exec, first};

use crate::Kind;

pub fn is_own(id: &str) -> bool {
    tting_task_manager_base::ids::is_id(id)
}

pub fn local_id(kind: Kind, given: &str) -> String {
    if is_own(given) {
        given.to_string()
    } else {
        tting_task_manager_base::ids::id_from_hash(&sha256_hex(format!("{}:{given}", kind.name())))
    }
}

pub fn resolve(c: &Connection, kind: Kind, given: &str) -> AppResult<String> {
    let given = given.trim().trim_start_matches('#');
    let alias = first(
        c,
        "SELECT id FROM import_ids WHERE record = ?1 AND given = ?2",
        (kind.name(), given),
        |r| r.get(0),
    )?;
    Ok(alias.unwrap_or_else(|| local_id(kind, given)))
}

/// `given` 이 이미 있는 `id` 를 가리키게 한다.
pub fn set_alias(c: &Connection, kind: Kind, given: &str, id: &str) -> AppResult<()> {
    if local_id(kind, given) == id {
        return Ok(());
    }
    exec(
        c,
        "INSERT INTO import_ids (record, given, id) VALUES (?1, ?2, ?3)
         ON CONFLICT (record, given) DO UPDATE SET id = excluded.id",
        (kind.name(), given, id),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_ids_become_the_same_local_id() {
        let own = tting_task_manager_base::ids::new_id();
        assert_eq!(local_id(Kind::Task, &own), own);
        let a = local_id(Kind::Task, "jira:OPS-12");
        assert_eq!(a, local_id(Kind::Task, "jira:OPS-12"));
        assert!(is_own(&a), "{a}");
        assert_ne!(a, local_id(Kind::Chat, "jira:OPS-12"));
        assert_ne!(a, local_id(Kind::Task, "jira:OPS-13"));
    }
}
