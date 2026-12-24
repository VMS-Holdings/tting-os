//! 새 버전 확인과 알림, 버전마다의 변경 사항 (`plugins.changes`).

use super::*;

/// 변경 사항 하나가 화면으로 나가는 길이.
const NOTES_MAX_CHARS: usize = 8000;

pub(super) fn update_subject(id: &str) -> String {
    format!("plugin_update:{id}")
}

impl PluginService {
    /// 이 컴퓨터와 앱에서 받을 수 있는 더 새 버전. 개발 폴더로 연 것과 배포가 끝난 것에는 없다.
    pub(super) fn newer_version(
        &self,
        reg: &Registry,
        id: &str,
        st: &PluginState,
    ) -> Option<String> {
        if state::dev_dir(id).is_some() || crate::superseded(id) {
            return None;
        }
        let (v, _) = self.pick(self.find(reg, id).ok()?, None).ok()?;
        registry::newer(&v.version, st.version.as_deref()?).then(|| v.version.clone())
    }

    /// 목록을 새로 받아 새 버전을 알린다. 올리는 것은 사람이 누를 때만 한다.
    pub async fn check_updates(&self) -> AppResult<()> {
        let reg = self.registry(true).await?;
        self.tell_updates(&reg);
        Ok(())
    }

    pub(super) fn tell_updates(&self, reg: &Registry) {
        for (id, st) in self.read_state() {
            let subject = update_subject(&id);
            let Some(ver) = self.newer_version(reg, &id, &st) else {
                self.ctx.events.resolved(&subject);
                continue;
            };
            if !st.enabled || st.told.as_ref() == Some(&ver) {
                continue;
            }
            if let Err(e) = self.update_state(&id, |s| {
                s.told = Some(ver.clone());
                s.update_error = None;
            }) {
                tracing::warn!(plugin = %id, error = %e, "plugin state write failed");
                continue;
            }
            let name = reg
                .plugins
                .iter()
                .find(|p| p.id == id)
                .map(|p| registry::localized(&p.name, &self.lang(), &id));
            self.ctx.events.resolved(&subject);
            self.ctx.events.notice_about(
                &subject,
                NoticeLevel::Info,
                "plugins.notice_update",
                json!({"name": name, "version": ver}),
                Some(json!({"screen": "plugins", "key": id, "tab": "changes"})),
            );
        }
    }

    /// 버전마다의 변경 사항, 새것부터. `new` 는 지금 업데이트하면 들어오는 버전이다.
    pub async fn changes(&self, id: &str) -> AppResult<Value> {
        let reg = self.registry(false).await?;
        let Some(p) = reg.plugins.iter().find(|p| p.id == id) else {
            return Ok(json!({"items": []}));
        };
        let st = self.read_state().remove(id).unwrap_or_default();
        let target = self.newer_version(&reg, id, &st);
        let installed = st.version.as_deref();
        let mut versions: Vec<_> = p
            .versions
            .iter()
            .filter(|v| {
                v.assets.contains_key(&self.platform) || v.assets.contains_key(registry::ANY)
            })
            .collect();
        versions.sort_by_key(|v| std::cmp::Reverse(registry::parse_ver(&v.version)));
        let items: Vec<Value> = versions
            .into_iter()
            .map(|v| {
                let coming = target.as_deref().is_some_and(|t| {
                    !registry::newer(&v.version, t)
                        && installed.is_some_and(|cur| registry::newer(&v.version, cur))
                });
                let needs_app = v.min_app_version.as_ref().filter(|min| {
                    self.app_version
                        .as_ref()
                        .is_some_and(|app| registry::newer(min, app))
                });
                json!({
                    "version": v.version,
                    "released_at": v.released_at,
                    "notes": v.notes.as_deref().map(|n| n.chars().take(NOTES_MAX_CHARS).collect::<String>()),
                    "url": self.remote.release_page(&reg.repo, &format!("{id}-v{}", v.version)),
                    "installed": installed == Some(v.version.as_str()),
                    "new": coming,
                    "needs_app": needs_app,
                })
            })
            .collect();
        Ok(json!({"items": items}))
    }
}
