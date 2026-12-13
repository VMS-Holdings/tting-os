//! 시스템 배치 주기 (`settings.loops` · `settings.set_loop`): config.yml `loops.<이름>`.
//! 기본값과 같은 값은 지워 둔다 (앱이 기본값을 바꾸면 따라가게).

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::{EditOp, LOOPS, loop_spec};
use tting_os_runtime::Ctx;

#[derive(Debug, Deserialize)]
pub struct LoopArgs {
    pub name: String,
    pub every_minutes: Option<u32>,
    pub enabled: Option<bool>,
    pub weekdays_only: Option<bool>,
}

pub fn view(ctx: &Arc<Ctx>) -> Value {
    let cfg = ctx.config();
    let items: Vec<Value> = LOOPS
        .iter()
        .map(|s| {
            let p = cfg.loop_plan(s.name);
            json!({
                "name": s.name,
                "server": s.server,
                "every_minutes": p.every_minutes,
                "default_minutes": s.default_minutes,
                "min_minutes": s.min_minutes,
                "max_minutes": s.max_minutes,
                "enabled": p.enabled,
                "weekdays_only": s.weekdays_only.map(|_| p.weekdays_only),
                "model_role": s.model_role,
            })
        })
        .collect();
    json!({"items": items})
}

pub fn set(ctx: &Arc<Ctx>, a: LoopArgs) -> AppResult<Value> {
    let spec = loop_spec(&a.name)
        .ok_or_else(|| AppError::invalid(format!("unknown batch: {}", a.name)))?;
    let key = |k: &str| ["loops", spec.name, k].map(String::from);
    let op = |k: &str, v: Option<serde_yaml::Value>| {
        let path = key(k);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        match v {
            Some(v) => EditOp::set(&path, v),
            None => EditOp::delete(&path),
        }
    };
    let mut ops = Vec::new();
    if let Some(n) = a.every_minutes {
        if !(spec.min_minutes..=spec.max_minutes).contains(&n) {
            return Err(AppError::invalid(format!(
                "{} interval must be {}–{} minutes",
                spec.name, spec.min_minutes, spec.max_minutes
            )));
        }
        ops.push(op(
            "every_minutes",
            (n != spec.default_minutes).then(|| n.into()),
        ));
    }
    if let Some(on) = a.enabled {
        ops.push(op("enabled", (!on).then(|| false.into())));
    }
    if let Some(w) = a.weekdays_only {
        let Some(default) = spec.weekdays_only else {
            return Err(AppError::invalid(format!(
                "{} has no weekdays-only option",
                spec.name
            )));
        };
        ops.push(op("weekdays_only", (w != default).then(|| w.into())));
    }
    if !ops.is_empty() {
        tting_os_config::edit_config_file(&ctx.paths, None, &ops)?;
        ctx.reload_config()?;
        ctx.events.emit("changed", json!({"scope": "settings"}));
    }
    Ok(view(ctx))
}
