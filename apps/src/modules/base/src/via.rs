//! 활동 기록의 출처: 누가(`app` · `agent` · `plugin:<id>`) 어느 경로(`screen` · `process`)로 바꿨나.

use serde::Deserialize;

/// 플러그인 `host.call` 이 인자에 넣는 `_via`. 플러그인이 보낸 값은 host.call 이 덮어쓴다.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Via {
    plugin: Option<String>,
    origin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Who {
    pub actor: String,
    pub origin: Option<String>,
}

impl Who {
    pub fn agent() -> Self {
        Self {
            actor: "agent".into(),
            origin: None,
        }
    }
}

impl Via {
    pub fn who(&self) -> Who {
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
