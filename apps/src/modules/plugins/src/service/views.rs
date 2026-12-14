//! 보기 자리(`tasks.view` …): 내장 보기 + 켜진 플러그인의 `contributes.views`, 교체할 보기 고르기.

use super::*;

impl PluginService {
    pub async fn views(&self, slot: &str) -> AppResult<Value> {
        let lang = self.lang();
        let mut items = crate::builtin_views(&self.ctx, &lang, slot);
        let list: Vec<Arc<Instance>> = self.instances.read().await.values().cloned().collect();
        for i in list {
            let msgs = Messages::load(&i.dir, &lang);
            for v in i.manifest.views.iter().filter(|v| v.slot == slot) {
                items.push(json!({
                    "key": format!("{}.{}", i.manifest.id, v.id),
                    "plugin": i.manifest.id, "id": v.id, "builtin": false,
                    "label": msgs.text(&v.label), "icon": v.icon, "order": v.order,
                    "replaces": v.replaces,
                }));
            }
        }
        items.sort_by_key(|v| v["order"].as_i64().unwrap_or(0));
        let chosen = state::read_views(&self.ctx.paths)
            .remove(slot)
            .unwrap_or_default();
        Ok(json!({"items": items, "chosen": chosen}))
    }

    /// `view` 자리에 `using` 을 쓴다. `None` 이면 원래 보기로 돌린다.
    pub async fn choose_view(
        &self,
        slot: &str,
        view: &str,
        using: Option<&str>,
    ) -> AppResult<Value> {
        let all = self.views(slot).await?;
        let items = all["items"].as_array().cloned().unwrap_or_default();
        let has = |k: &str| items.iter().any(|v| v["key"] == k);
        let fits =
            using.is_none_or(|u| items.iter().any(|v| v["key"] == u && v["replaces"] == view));
        if !has(view) || !fits {
            return Err(AppError::invalid(format!("{slot}: {view} -> {using:?}"))
                .with_key("server.error.plugin_view_invalid", vars(&[("view", view)])));
        }
        let mut all = state::read_views(&self.ctx.paths);
        let slot_map = all.entry(slot.to_string()).or_default();
        match using {
            Some(u) => slot_map.insert(view.to_string(), u.to_string()),
            None => slot_map.remove(view),
        };
        state::write_views(&self.ctx.paths, &all)?;
        self.changed();
        Ok(json!({"ok": true}))
    }
}
