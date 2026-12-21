//! 이 컴퓨터의 Teams 연결: 비밀 없이 저장하고, 로그인한 계정이 여럿이어도 연결은 하나다.

use tting_task_manager_accounts::flow::{Outcome, Request};
use tting_task_manager_accounts::{local, providers, store};
use tting_task_manager_base::AppResult;
use tting_task_manager_teams::fake::Fake;
use tting_task_manager_teams::{Account, State};
use tting_task_manager_testkit::TestCtx;

async fn connect(t: &TestCtx, app: &Fake) -> AppResult<(String, String, bool)> {
    let p = providers::provider("teams").unwrap();
    let setup = p.setup(None).unwrap();
    match local::connect_teams(&t.ctx, app, p, setup, &Request::default()).await? {
        Outcome::Saved {
            connection,
            identity,
            renewed,
            ..
        } => Ok((connection, identity, renewed)),
        _ => panic!("not saved"),
    }
}

#[tokio::test]
async fn one_connection_reads_every_signed_in_account() {
    let t = TestCtx::new("{}");
    let app = Fake::default();
    let (key, identity, renewed) = connect(&t, &app).await.unwrap();
    assert_eq!((identity.as_str(), renewed), ("alex@example.com", false));
    let cfg = t.ctx.config();
    let (name, a) = local::account(&cfg, "teams").unwrap();
    assert!(store::writable(a) && store::is_task(a));
    assert_eq!(cfg.connection_of(name).unwrap().1.name, "Alex Morgan");

    app.now.lock().unwrap().accounts.push(Account {
        id: "t2:u2".into(),
        name: "Alex M.".into(),
        ..Default::default()
    });
    let (again, identity, renewed) = connect(&t, &app).await.unwrap();
    assert_eq!((again, renewed), (key, true));
    assert_eq!(identity, "alex@example.com, Alex M.");
    let cfg = t.ctx.config();
    assert_eq!((cfg.connections.len(), cfg.accounts.len()), (1, 1));
}

#[tokio::test]
async fn says_what_the_user_has_to_fix() {
    let t = TestCtx::new("{}");
    let app = Fake::default();
    for (state, key) in [
        (State::NoPermission, "server.error.teams_permission"),
        (State::NotInstalled, "server.error.teams_not_installed"),
        (State::LoggedOut, "server.error.teams_logged_out"),
        (State::Unsupported, "server.error.teams_unsupported"),
    ] {
        app.status.lock().unwrap().state = state;
        assert_eq!(connect(&t, &app).await.unwrap_err().key(), Some(key));
    }
    assert!(t.ctx.config().connections.is_empty());
    // 꺼져 있어도 디스크에 있는 것은 읽는다
    app.status.lock().unwrap().state = State::NotRunning;
    connect(&t, &app).await.unwrap();
}
