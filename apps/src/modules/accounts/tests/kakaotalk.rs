//! 이 컴퓨터의 카카오톡 연결: 비밀 없이 저장하고, 컴퓨터에 하나만 둔다.

use tting_task_manager_accounts::flow::{Outcome, Request};
use tting_task_manager_accounts::{local, providers, store};
use tting_task_manager_kakaotalk::State;
use tting_task_manager_kakaotalk::fake::Fake;
use tting_task_manager_testkit::TestCtx;

async fn connect(t: &TestCtx, app: &Fake) -> tting_task_manager_base::AppResult<Outcome> {
    let p = providers::provider("kakaotalk").unwrap();
    let setup = p.setup(None).unwrap();
    local::connect_kakaotalk(&t.ctx, app, p, setup, &Request::default()).await
}

#[tokio::test]
async fn connects_once_per_computer() {
    let t = TestCtx::new("{}");
    let app = Fake::default();
    let Outcome::Saved {
        connection,
        accounts,
        identity,
        renewed,
    } = connect(&t, &app).await.unwrap()
    else {
        panic!("not saved");
    };
    assert_eq!((identity.as_str(), renewed), ("알렉스", false));
    let cfg = t.ctx.config();
    let (name, a) = local::account(&cfg, "kakaotalk").unwrap();
    assert_eq!(vec![name.clone()], accounts);
    assert!(
        store::writable(a) && store::is_task(a),
        "쓰기와 Task 로 보기는 켠 채 시작한다"
    );
    assert!(!local::opens_rooms(a), "방 열어 읽기는 꺼 둔 채 시작한다");

    // 카카오톡에 다른 사람이 로그인해도 같은 연결이다
    *app.me.lock().unwrap() = Some("샘".into());
    let Outcome::Saved {
        connection: again,
        renewed,
        ..
    } = connect(&t, &app).await.unwrap()
    else {
        panic!("not saved");
    };
    assert_eq!((again, renewed), (connection.clone(), true));
    let cfg = t.ctx.config();
    assert_eq!((cfg.connections.len(), cfg.accounts.len()), (1, 1));
    let label = store::identity_of(cfg.connections[&connection].identity.as_ref()).1;
    assert_eq!(label.as_deref(), Some("샘"));
}

#[tokio::test]
async fn starts_without_what_the_user_turned_off() {
    let t = TestCtx::new("{}");
    let p = providers::provider("kakaotalk").unwrap();
    let req = Request {
        start: store::Start {
            task: false,
            write: false,
        },
        ..Default::default()
    };
    local::connect_kakaotalk(&t.ctx, &Fake::default(), p, p.setup(None).unwrap(), &req)
        .await
        .unwrap();
    let cfg = t.ctx.config();
    let (_, a) = local::account(&cfg, "kakaotalk").unwrap();
    assert!(!store::writable(a) && !store::is_task(a));
}

#[tokio::test]
async fn says_what_the_user_has_to_fix() {
    let t = TestCtx::new("{}");
    let app = Fake::default();
    for (state, key) in [
        (State::NoPermission, "server.error.kakaotalk_permission"),
        (State::NotRunning, "server.error.kakaotalk_not_running"),
        (State::LoggedOut, "server.error.kakaotalk_logged_out"),
        (State::Unsupported, "server.error.kakaotalk_unsupported"),
    ] {
        app.status.lock().unwrap().state = state;
        assert_eq!(connect(&t, &app).await.unwrap_err().key(), Some(key));
    }
    assert!(t.ctx.config().connections.is_empty());
}
