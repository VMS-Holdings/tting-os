//! 이 컴퓨터의 실제 Teams 를 읽는다. 대화 내용은 찍지 않고 개수만 낸다.
//! `TTING_TASK_MANAGER_TEAMS_DIR=<Teams 폴더> cargo test -p tting-task-manager-teams --test live -- --ignored --nocapture`

use std::time::Instant;

use tting_task_manager_teams::{Live, Teams};

#[tokio::test]
#[ignore = "needs a signed-in Teams app"]
async fn reads_what_is_on_this_computer() {
    let app = Live::here();
    println!("{:?}", app.status().await);
    let t = Instant::now();
    let s = app.read().await.unwrap();
    println!("read in {:?}", t.elapsed());
    println!(
        "{} accounts, {} messages",
        s.accounts.len(),
        s.messages.len()
    );
    for r in &s.rooms {
        let n = s.messages_in(&r.id).count();
        println!(
            "{:?}: {n} messages, {} unread, {:?} members",
            r.kind, r.unread, r.members
        );
    }
    let t = Instant::now();
    app.read().await.unwrap();
    println!("unchanged in {:?}", t.elapsed());
}
