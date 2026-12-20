//! `host.call`: 플러그인이 부르는 앱 RPC — 범위 검사 · 처음 쓸 때 승인 · Settings 의 켜고 끄기 · 이벤트 전달.

use std::collections::BTreeMap;

use crate::access::{self, Decision, Grant, Origin};

use super::*;

const ASK_TIMEOUT: Duration = Duration::from_secs(120);
const EVENT_TIMEOUT: Duration = Duration::from_secs(5);

fn forbidden(id: &str, why: &str) -> AppError {
    AppError::forbidden(format!("plugin {id}: {why}")).with_key(
        "server.error.plugin_forbidden",
        vars(&[("id", id), ("reason", why)]),
    )
}

impl PluginService {
    /// app-server 가 RPC 를 다 만든 뒤 넘긴다. 플러그인 RPC 도 그 안에 있어 약한 참조로 든다.
    pub fn bind_app_rpc(&self, rpc: &Arc<tting_task_manager_server_kit::Rpc>) {
        let _ = self.app_rpc.set(Arc::downgrade(rpc));
    }

    fn grants(&self, id: &str) -> BTreeMap<String, String> {
        self.read_state()
            .get(id)
            .map(|s| s.grants.clone())
            .unwrap_or_default()
    }

    /// 선언했고 꺼지지 않은 범위. 화면이 이벤트를 거르는 데 쓴다.
    pub(super) fn open_scopes(&self, m: &Manifest, builtin: bool) -> Vec<String> {
        if builtin {
            return m.permissions.app.clone();
        }
        let g = self.grants(&m.id);
        m.permissions
            .app
            .iter()
            .filter(|s| matches!(access::grant_of(&g, s), Grant::Allow | Grant::Screen))
            .cloned()
            .collect()
    }

    pub async fn host_call(
        &self,
        id: &str,
        method: &str,
        mut args: Value,
        origin: Origin,
    ) -> AppResult<Value> {
        let inst = self.instance(id).await.ok_or_else(|| not_running(id))?;
        let m = &inst.manifest;
        loop {
            let waiter = self.grants_changed.notified();
            match access::decide(&m.permissions.app, &self.grants(id), method, origin) {
                Decision::Allow => break,
                // 내장 window 는 앱 설치로 동의했다: 처음 쓸 때 묻는 범위도 열려 있다.
                Decision::Ask(_) if inst.builtin => break,
                Decision::Deny(why) => return Err(forbidden(id, &why)),
                Decision::Ask(scope) => {
                    self.ask(&inst, scope);
                    if tokio::time::timeout(ASK_TIMEOUT, waiter).await.is_err() {
                        return Err(forbidden(id, &format!("{scope} was not approved")));
                    }
                }
            }
        }
        let rpc = self
            .app_rpc
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| AppError::unavailable("app RPC is not ready"))?;
        if args.is_null() {
            args = json!({});
        }
        if let Value::Object(o) = &mut args
            && inst.builtin
        {
            // 내장 window 의 화면은 앱 자신이라 활동 기록 출처가 `app` 이다. 보낸 값은 버린다.
            o.remove("_via");
            o.remove("source");
        } else if let Value::Object(o) = &mut args {
            let origin = match origin {
                Origin::Screen => "screen",
                Origin::Process => "process",
            };
            o.insert("_via".into(), json!({"plugin": id, "origin": origin}));
            if method == "app.capture" {
                o.insert("source".into(), json!(format!("plugin:{id}")));
            }
        }
        tracing::info!(plugin = %id, method, origin = ?origin, "plugin host.call");
        rpc.call(method, args).await
    }

    fn ask(&self, inst: &Instance, scope: &str) {
        let msgs = self.messages(inst);
        let reason = inst
            .manifest
            .permissions
            .reasons
            .get(scope)
            .and_then(Value::as_str);
        self.ctx.events.emit(
            "plugin_ask",
            json!({
                "id": inst.manifest.id, "name": msgs.text(&inst.manifest.name),
                "scope": scope, "reason": reason.map(|r| msgs.text(r)),
            }),
        );
    }

    /// 플러그인 화면의 그 플러그인 권한 목록.
    pub async fn permissions(&self, id: &str) -> AppResult<Value> {
        let (dir, m, _) =
            state::current_dir(&self.ctx.paths, id).ok_or_else(|| not_installed(id))?;
        let g = self.grants(id);
        let msgs = Messages::load(&dir, &self.lang());
        let mut items: Vec<Value> = m
            .permissions
            .app
            .iter()
            .map(|s| {
                json!({
                    "scope": s,
                    "action": access::ACTIONS.contains(&s.as_str()),
                    "state": access::grant_of(&g, s),
                    "choices": access::choices(s),
                    "reason": m.permissions.reasons.get(s).and_then(Value::as_str).map(|r| msgs.text(r)),
                })
            })
            .collect();
        if !m.permissions.network.is_empty() {
            items.push(json!({
                "scope": access::NETWORK, "action": false,
                "state": access::grant_of(&g, access::NETWORK),
                "choices": access::choices(access::NETWORK),
                "hosts": m.permissions.network,
            }));
        }
        Ok(json!({"items": items}))
    }

    /// `state` 가 `None` 이면 처음 상태(설치 동의 · 처음 쓸 때 묻기)로 돌린다.
    pub async fn grant(&self, id: &str, scope: &str, grant: Option<&str>) -> AppResult<Value> {
        let (dir, m, _) =
            state::current_dir(&self.ctx.paths, id).ok_or_else(|| not_installed(id))?;
        let declared = m.permissions.app.iter().any(|s| s == scope)
            || (scope == access::NETWORK && !m.permissions.network.is_empty());
        let bad = || {
            AppError::invalid(format!("{id}: {scope} = {grant:?}")).with_key(
                "server.error.plugin_grant_invalid",
                vars(&[("scope", scope)]),
            )
        };
        if !declared || grant.is_some_and(|g| !access::choices(scope).contains(&g)) {
            return Err(bad());
        }
        let before = access::grant_of(&self.grants(id), scope);
        self.update_state(id, |s| match grant {
            Some(g) => {
                s.grants.insert(scope.to_string(), g.to_string());
            }
            None => {
                s.grants.remove(scope);
            }
        })?;
        self.grants_changed.notify_waiters();
        let after = access::grant_of(&self.grants(id), scope);
        if scope == access::NETWORK && before != after && self.instance(id).await.is_some() {
            self.start(&dir, state::dev_dir(id).is_some()).await?;
        }
        self.changed();
        Ok(json!({"ok": true}))
    }

    /// 범위에 맞는 서버 이벤트만 `event { kind, data }` 알림으로 보낸다.
    pub async fn forward_event(&self, kind: &str, data: &Value) {
        let Some(scope) = access::event_scope(kind, data["scope"].as_str()) else {
            return;
        };
        let list: Vec<Arc<Instance>> = self.instances.read().await.values().cloned().collect();
        for i in list.into_iter().filter(|i| i.events) {
            if !self
                .open_scopes(&i.manifest, i.builtin)
                .iter()
                .any(|s| s == scope)
            {
                continue;
            }
            if let Some(p) = &i.proc {
                p.notify("event", json!({"kind": kind, "data": data}), EVENT_TIMEOUT)
                    .await;
            }
        }
    }
}
