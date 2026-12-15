//! 할 일 활동 기록 (`item_activity`): 무엇을 · 누가(앱 화면 · 에이전트 · 플러그인) · 어느 경로로 바꿨나.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_os_base::AppResult;
use tting_os_db::rusqlite::{Connection, params};
use tting_os_db::{Json, Ms, RowExt, Store, all, exec};

/// 플러그인 `host.call` 이 인자에 넣는 `_via`. 플러그인이 보낸 값은 host.call 이 덮어쓴다.
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct Via {
    plugin: Option<String>,
    origin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Who {
    pub actor: String,
    pub origin: Option<String>,
}

impl Who {
    pub(crate) fn agent() -> Self {
        Self {
            actor: "agent".into(),
            origin: None,
        }
    }
}

impl Via {
    pub(crate) fn who(&self) -> Who {
        match self.plugin.as_deref().filter(|p| !p.is_empty()) {
            Some(p) => Who {
                actor: format!("plugin:{p}"),
                origin: self
                    .origin
                    .clone()
                    .filter(|o| matches!(o.as_str(), "screen" | "process")),
            },
            None => Who {
                actor: "app".into(),
                origin: None,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Entry {
    pub action: String,
    pub actor: String,
    pub origin: Option<String>,
    pub detail: Value,
    pub at: chrono::DateTime<chrono::Utc>,
}

pub(crate) async fn record(
    db: &Store,
    item_id: &str,
    action: &'static str,
    who: &Who,
    detail: Value,
) -> AppResult<()> {
    let (id, who) = (item_id.to_owned(), who.clone());
    db.write(move |tx| {
        exec(
            tx,
            "INSERT INTO item_activity (item_id, action, actor, origin, detail, at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![id, action, who.actor, who.origin, Json(detail), Ms::now()],
        )?;
        Ok(())
    })
    .await
}

/// 새것부터.
pub(crate) fn list_in(c: &Connection, item_id: &str) -> AppResult<Vec<Entry>> {
    all(
        c,
        "SELECT action, actor, origin, detail, at FROM item_activity WHERE item_id = ?1 ORDER BY seq DESC LIMIT 200",
        [item_id],
        |r| {
            Ok(Entry {
                action: r.get("action")?,
                actor: r.get("actor")?,
                origin: r.get("origin")?,
                detail: r.json("detail")?,
                at: r.time("at")?,
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn via_names_the_plugin_and_drops_unknown_origins() {
        let v: Via =
            serde_json::from_value(serde_json::json!({"plugin": "folders", "origin": "screen"}))
                .unwrap();
        assert_eq!(v.who().actor, "plugin:folders");
        assert_eq!(v.who().origin.as_deref(), Some("screen"));
        let v: Via =
            serde_json::from_value(serde_json::json!({"plugin": "folders", "origin": "x"}))
                .unwrap();
        assert_eq!(v.who().origin, None);
        assert_eq!(Via::default().who().actor, "app");
    }
}
