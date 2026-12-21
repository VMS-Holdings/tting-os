//! 이 컴퓨터에 깔린 앱을 읽는 연결(카카오톡 · Teams · LINE · WhatsApp · 메시지). 비밀이 없고, 상태는 그때그때 앱과 OS 허락에서 읽는다.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_chats::{self as chats, App, Chats};
use tting_task_manager_config::{AccountConfig, Config, EditOp};
use tting_task_manager_kakaotalk::{self as kakaotalk, KakaoTalk};
use tting_task_manager_platform::ax::{self, Pane};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{Rpc, require_screen};
use tting_task_manager_teams::{self as teams, Teams};

use crate::flow::{Outcome, Request};
use crate::providers::{Method, Provider, Setup};
use crate::store::{self, AccountEntry, Identity, Save};
use crate::{collect_now, names};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum LocalApp {
    Kakaotalk,
    Teams,
    /// 읽기만 하는 앱
    Chats(App),
}

impl TryFrom<String> for LocalApp {
    type Error = String;

    fn try_from(source: String) -> Result<Self, String> {
        Self::of(&source).ok_or_else(|| format!("app: {source}"))
    }
}

/// 앱을 지금 쓸 수 있는가. `state` 는 연결 목록의 상태이기도 하다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LocalStatus {
    pub state: &'static str,
    /// 손쉬운 사용 허락
    pub accessibility: bool,
    /// 전체 디스크 접근 허락
    pub full_disk: bool,
    /// 이 OS 에서 보낼 수 있는가
    pub sends: bool,
}

#[derive(Deserialize)]
struct AppArgs {
    app: LocalApp,
}

#[derive(Deserialize)]
struct PermitArgs {
    app: LocalApp,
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

const CONNECTED: &str = "connected";
const NEEDS_PERMISSION: &str = "needs_permission";
const LOGGED_OUT: &str = "logged_out";
const NOT_RUNNING: &str = "not_running";
const NOT_INSTALLED: &str = "not_installed";
const UNSUPPORTED: &str = "unsupported";

impl LocalApp {
    pub fn of(source: &str) -> Option<Self> {
        match source {
            kakaotalk::SOURCE => Some(Self::Kakaotalk),
            teams::SOURCE => Some(Self::Teams),
            other => App::of(other).map(Self::Chats),
        }
    }

    pub async fn status(self) -> LocalStatus {
        match self {
            Self::Kakaotalk => {
                use kakaotalk::State;
                let s = kakaotalk::app().status().await;
                LocalStatus {
                    state: match s.state {
                        State::Ready => CONNECTED,
                        State::NoPermission => NEEDS_PERMISSION,
                        State::LoggedOut => LOGGED_OUT,
                        State::NotRunning => NOT_RUNNING,
                        State::Unsupported => UNSUPPORTED,
                    },
                    accessibility: !matches!(s.state, State::NoPermission | State::Unsupported),
                    full_disk: s.notices,
                    sends: s.state != State::Unsupported,
                }
            }
            Self::Teams => {
                use teams::State;
                let s = teams::app().status().await;
                LocalStatus {
                    state: match s.state {
                        State::Ready => CONNECTED,
                        State::NoPermission => NEEDS_PERMISSION,
                        State::LoggedOut => LOGGED_OUT,
                        State::NotRunning => NOT_RUNNING,
                        State::NotInstalled => NOT_INSTALLED,
                        State::Unsupported => UNSUPPORTED,
                    },
                    accessibility: s.accessibility,
                    full_disk: !matches!(s.state, State::NoPermission | State::Unsupported),
                    sends: s.sends,
                }
            }
            Self::Chats(app) => {
                use chats::State;
                let state = chats::here().state(app).await;
                LocalStatus {
                    state: match state {
                        State::Ready => CONNECTED,
                        State::NoPermission => NEEDS_PERMISSION,
                        State::LoggedOut => LOGGED_OUT,
                        State::NotRunning => NOT_RUNNING,
                        State::NotInstalled => NOT_INSTALLED,
                        State::Unsupported => UNSUPPORTED,
                    },
                    accessibility: false,
                    full_disk: !matches!(state, State::NoPermission | State::Unsupported),
                    sends: false,
                }
            }
        }
    }

    fn launch(self) -> AppResult<()> {
        match self {
            Self::Kakaotalk => ax::launch(kakaotalk::BUNDLE_ID),
            Self::Teams => teams::launch(),
            Self::Chats(app) => app.launch(),
        }
    }
}

pub(crate) fn rpc(ctx: &Arc<Ctx>, r: &mut Rpc) {
    r.handle(ctx, "local_app.status", |_, a: AppArgs| async move {
        Ok(a.app.status().await)
    });
    r.handle(ctx, "local_app.permit", |_, a: PermitArgs| async move {
        require_screen()?;
        let now = a.app.status().await;
        let (pane, granted) = match a.pane {
            PaneArg::Accessibility => (Pane::Accessibility, now.accessibility),
            PaneArg::FullDisk => (Pane::FullDisk, now.full_disk),
        };
        if !granted {
            ax::request(pane)?;
        }
        Ok(json!({"ok": true, "granted": granted}))
    });
    r.handle(ctx, "local_app.launch", |_, a: AppArgs| async move {
        require_screen()?;
        a.app.launch()?;
        Ok(json!({"ok": true}))
    });
    r.handle(
        ctx,
        "kakaotalk.set_open_rooms",
        |c, a: RoomsArgs| async move { set_open_rooms(&c, &a.account, a.enabled) },
    );
}

fn set_open_rooms(ctx: &Arc<Ctx>, account: &str, on: bool) -> AppResult<Value> {
    if store::require_account(&ctx.config(), account)?.source != kakaotalk::SOURCE {
        return Err(AppError::invalid(format!("{account}: not KakaoTalk")));
    }
    let op = EditOp::set(&["accounts", account, kakaotalk::OPEN_ROOMS], on);
    tting_task_manager_config::edit_config_file(&ctx.paths, None, &[op])?;
    ctx.reload_config()?;
    ctx.events.changed("accounts");
    Ok(json!({"account": account, "open_rooms": on}))
}

pub fn opens_rooms(a: &AccountConfig) -> bool {
    let on = a.extra.get(kakaotalk::OPEN_ROOMS);
    on.and_then(serde_yaml::Value::as_bool) == Some(true)
}

/// 이 앱의 계정. 컴퓨터에 앱이 하나라 계정도 하나다.
pub fn account<'a>(cfg: &'a Config, source: &str) -> Option<(&'a String, &'a AccountConfig)> {
    cfg.accounts.iter().find(|(_, a)| a.source == source)
}

pub(crate) async fn connect(
    ctx: &Arc<Ctx>,
    p: &Provider,
    setup: &Setup,
    req: &Request,
) -> AppResult<Outcome> {
    match LocalApp::of(p.id) {
        Some(LocalApp::Kakaotalk) => {
            connect_kakaotalk(ctx, kakaotalk::app().as_ref(), p, setup, req).await
        }
        Some(LocalApp::Teams) => connect_teams(ctx, teams::app().as_ref(), p, setup, req).await,
        Some(LocalApp::Chats(app)) => {
            connect_chats(ctx, chats::here().as_ref(), app, p, setup, req).await
        }
        None => Err(AppError::invalid(format!(
            "{}: not an app on this computer",
            p.id
        ))),
    }
}

pub async fn connect_kakaotalk(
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
    let identity = Identity {
        id: me.clone(),
        label: me.clone(),
        ..Default::default()
    };
    save(ctx, p, setup, req, identity, &me)
}

/// 앱에 로그인한 계정이 여럿이면 모두 한 연결로 읽는다.
pub async fn connect_teams(
    ctx: &Arc<Ctx>,
    app: &dyn Teams,
    p: &Provider,
    setup: &Setup,
    req: &Request,
) -> AppResult<Outcome> {
    let now = app.read().await?;
    let list = |f: &dyn Fn(&teams::Account) -> &str| {
        now.accounts.iter().map(f).collect::<Vec<_>>().join(", ")
    };
    let identity = Identity {
        id: list(&|a| &a.id),
        label: list(&|a| a.email.as_deref().unwrap_or(&a.name)),
        ..Default::default()
    };
    save(ctx, p, setup, req, identity, &list(&|a| &a.name))
}

/// 앱이 로그인한 계정을 적어 두지 않으면 앱 이름으로 저장한다.
pub async fn connect_chats(
    ctx: &Arc<Ctx>,
    here: &dyn Chats,
    app: App,
    p: &Provider,
    setup: &Setup,
    req: &Request,
) -> AppResult<Outcome> {
    here.state(app).await.check(app)?;
    let accounts = here.accounts(app).await?;
    let label = match accounts.is_empty() {
        true => app.name().to_string(),
        false => accounts.join(", "),
    };
    let identity = Identity {
        id: label.clone(),
        label,
        ..Default::default()
    };
    save(ctx, p, setup, req, identity, app.name())
}

/// 비밀 없이 저장한다. 다른 사람으로 다시 로그인했어도 같은 연결을 잇는다.
fn save(
    ctx: &Arc<Ctx>,
    p: &Provider,
    setup: &Setup,
    req: &Request,
    identity: Identity,
    default_name: &str,
) -> AppResult<Outcome> {
    let source = p.id;
    let cfg = ctx.config();
    let had = account(&cfg, source)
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
        source: Some(source),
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
            default_name: names::unused(&cfg, default_name),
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
    tokio::spawn(collect_now(ctx.clone(), source));
    Ok(Outcome::Saved {
        connection: key,
        accounts,
        identity: identity.label,
        renewed,
    })
}
