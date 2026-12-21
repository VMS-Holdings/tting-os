//! 이 Mac 의 LINE · WhatsApp · 메시지 연결: 읽기만 하고, 할 일로 보지 않는다.

use tting_task_manager_accounts::flow::{Outcome, Request};
use tting_task_manager_accounts::{local, providers, store};
use tting_task_manager_base::AppResult;
use tting_task_manager_chats::fake::Fake;
use tting_task_manager_chats::{App, State};
use tting_task_manager_testkit::TestCtx;

async fn connect(t: &TestCtx, here: &Fake, app: App) -> AppResult<String> {
    let p = providers::provider(app.source()).unwrap();
    let setup = p.setup(None).unwrap();
    match local::connect_chats(&t.ctx, here, app, p, setup, &Request::default()).await? {
        Outcome::Saved { identity, .. } => Ok(identity),
        _ => panic!("not saved"),
    }
}

#[tokio::test]
async fn connects_to_read_only() {
    let t = TestCtx::new("{}");
    let here = Fake::default();
    for (app, who) in [
        (App::Line, "LINE"),
        (App::Whatsapp, "WhatsApp"),
        (App::AppleMessages, "alex@example.com, +821055500000"),
    ] {
        assert_eq!(connect(&t, &here, app).await.unwrap(), who);
        let cfg = t.ctx.config();
        let (name, a) = local::account(&cfg, app.source()).unwrap();
        assert!(!store::writable(a) && !store::is_task(a), "{app:?}");
        assert_eq!(cfg.connection_of(name).unwrap().1.name, app.name());
    }
    assert_eq!(t.ctx.config().connections.len(), 3);
}

#[tokio::test]
async fn says_what_the_user_has_to_fix() {
    let t = TestCtx::new("{}");
    let here = Fake::default();
    for (state, key) in [
        (State::NoPermission, "server.error.chats_permission"),
        (State::NotInstalled, "server.error.chats_not_installed"),
        (State::LoggedOut, "server.error.chats_logged_out"),
        (State::Unsupported, "server.error.chats_unsupported"),
    ] {
        here.set(App::Whatsapp, state);
        let e = connect(&t, &here, App::Whatsapp).await.unwrap_err();
        assert_eq!(e.key(), Some(key));
    }
    assert!(t.ctx.config().connections.is_empty());
}

#[test]
fn every_local_app_is_known_by_its_provider_id() {
    let of = |s: &str| serde_json::from_value::<local::LocalApp>(s.into());
    for p in ["kakaotalk", "teams", "line", "whatsapp", "apple_messages"] {
        assert_eq!(Some(of(p).unwrap()), local::LocalApp::of(p));
        assert!(providers::provider(p).is_ok());
    }
    assert!(of("slack").is_err());
}
