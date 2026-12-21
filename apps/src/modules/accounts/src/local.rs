//! 이 컴퓨터에 깔린 앱을 읽는 연결(카카오톡). 비밀이 없고, 상태는 그때그때 앱과 OS 허락에서 읽는다.

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{AccountConfig, Config, EditOp};
use tting_task_manager_kakaotalk::{BUNDLE_ID, KakaoTalk, OPEN_ROOMS, SOURCE, State};
use tting_task_manager_platform::ax::{self, Pane};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc, require_screen};

use crate::flow::{Outcome, Request};
use crate::providers::{Method, Provider, Setup};
use crate::store::{self, AccountEntry, Identity, Save};
use crate::{collect_now, names};

#[derive(Deserialize)]
struct PermitArgs {
    pane: PaneArg,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum PaneArg {
    Accessibility,
    FullDisk,
}

#[derive(Deserialize)]
struct RoomsArgs {
    account: String,
    enabled: bool,
}

pub(crate) fn rpc(ctx: &Arc<Ctx>, r: &mut Rpc) {
    r.handle(ctx, "kakaotalk.status", |_, _: NoArgs| async move {
        Ok(tting_task_manager_kakaotalk::app().status().await)
    });
    r.handle(ctx, "kakaotalk.permit", |_, a: PermitArgs| async move {
        require_screen()?;
        let now = tting_task_manager_kakaotalk::app().status().await;
        let (pane, granted) = match a.pane {
            PaneArg::Accessibility => (Pane::Accessibility, now.state != State::NoPermission),
            PaneArg::FullDisk => (Pane::FullDisk, now.notices),
        };
        if !granted {
            ax::request(pane)?;
        }
        Ok(json!({"ok": true, "granted": granted}))
    });
    r.handle(ctx, "kakaotalk.launch", |_, _: NoArgs| async move {
        require_screen()?;
        ax::launch(BUNDLE_ID)?;
        Ok(json!({"ok": true}))
    });
    r.handle(
        ctx,
        "kakaotalk.set_open_rooms",
        |c, a: RoomsArgs| async move { set_open_rooms(&c, &a.account, a.enabled) },
    );
}

fn set_open_rooms(ctx: &Arc<Ctx>, account: &str, on: bool) -> AppResult<Value> {
    if store::require_account(&ctx.config(), account)?.source != SOURCE {
        return Err(AppError::invalid(format!("{account}: not KakaoTalk")));
    }
    let op = EditOp::set(&["accounts", account, OPEN_ROOMS], on);
    tting_task_manager_config::edit_config_file(&ctx.paths, None, &[op])?;
    ctx.reload_config()?;
    ctx.events.changed("accounts");
    Ok(json!({"account": account, "open_rooms": on}))
}

pub fn opens_rooms(a: &AccountConfig) -> bool {
    a.extra.get(OPEN_ROOMS).and_then(serde_yaml::Value::as_bool) == Some(true)
}

/// 카카오톡 계정. 컴퓨터에 카카오톡이 하나라 계정도 하나다.
pub fn kakaotalk(cfg: &Config) -> Option<(&String, &AccountConfig)> {
    cfg.accounts.iter().find(|(_, a)| a.source == SOURCE)
}

pub(crate) async fn status() -> &'static str {
    match tting_task_manager_kakaotalk::app().status().await.state {
        State::Ready => "connected",
        State::NoPermission => "needs_permission",
        State::LoggedOut => "logged_out",
        State::NotRunning => "not_running",
        State::Unsupported => "unsupported",
    }
}

pub async fn connect(
    ctx: &Arc<Ctx>,
    app: &dyn KakaoTalk,
    p: &Provider,
    setup: &Setup,
    req: &Request,
) -> AppResult<Outcome> {
    app.status().await.state.check()?;
    let me = app.me().await?.ok_or_else(|| {
        AppError::unavailable("the chat with yourself is not in the KakaoTalk list")
            .with_key("server.error.kakaotalk_screen", Default::default())
    })?;
    let cfg = ctx.config();
    let identity = Identity {
        id: me.clone(),
        label: me.clone(),
        ..Default::default()
    };
    // 다른 사람으로 다시 로그인했어도 같은 연결을 잇는다
    let had = kakaotalk(&cfg)
        .and_then(|(n, _)| cfg.connection_of(n))
        .map(|(k, _)| k.clone());
    let renewed = had.is_some();
    let key = had.unwrap_or_else(|| store::new_connection_key(&cfg, p.id, &identity));
    let name = match req.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => Some(names::check(&cfg, n, Some(&key))?),
        None => None,
    };
    let note = names::check_note(req.note.as_deref().unwrap_or_default())?;
    let entry = AccountEntry {
        source: Some(SOURCE),
        mcp_url: None,
        server: None,
        username: None,
    };
    let (mut ops, accounts) = store::save_ops(
        &cfg,
        &key,
        &Save {
            provider: p.id,
            setup: setup.id,
            method: Method::LocalApp.as_str(),
            username: None,
            identity: &identity,
            vault: cfg.default_vault(),
            name: name.as_deref(),
            default_name: names::unused(&cfg, &me),
            note: note.as_deref(),
            accounts: vec![entry],
        },
    );
    for (e, n) in setup.endpoints.iter().zip(&accounts) {
        ops.extend(store::start_write(&cfg, n, e.caps, req.start));
        ops.extend(store::start_task(&cfg, n, e.source, req.start));
    }
    tting_task_manager_config::edit_config_file(&ctx.paths, None, &ops)?;
    ctx.reload_config()?;
    ctx.events.changed("accounts");
    tokio::spawn(collect_now(ctx.clone(), SOURCE));
    Ok(Outcome::Saved {
        connection: key,
        accounts,
        identity: me,
        renewed,
    })
}
