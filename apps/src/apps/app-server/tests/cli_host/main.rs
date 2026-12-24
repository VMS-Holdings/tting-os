//! 앱 서버를 끄고 켜도 답하던 CLI 가 이어지는지, 진짜 실행 파일(앱 서버 · 호스트)과 가짜 CLI 로 본다.
//! 가짜 CLI 도 이 실행 파일이라 표준 시험 틀을 쓰지 않는다 (`harness = false`). 세 OS 에서 같은 시험이 돈다.

mod bench;
mod fake;
mod host;

use std::time::Duration;

use bench::{Bench, End, HostNow};
use serde_json::json;

fn main() {
    if std::env::var_os(fake::LOG_ENV).is_some() {
        fake::main();
    }
    let only: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .collect();
    let listing = std::env::args().any(|a| a == "--list");
    let tests: [(&str, fn()); 15] = [
        (
            "answers_go_on_over_every_kind_of_restart",
            answers_go_on_over_every_kind_of_restart,
        ),
        ("runs_go_on_without_a_resume", runs_go_on_without_a_resume),
        (
            "an_approval_asked_while_away_can_be_answered",
            an_approval_asked_while_away_can_be_answered,
        ),
        (
            "a_turn_that_ends_while_away_is_saved",
            a_turn_that_ends_while_away_is_saved,
        ),
        (
            "words_between_tools_are_kept_where_they_were_said",
            words_between_tools_are_kept_where_they_were_said,
        ),
        (
            "stop_ends_the_cli_and_its_children",
            stop_ends_the_cli_and_its_children,
        ),
        (
            "quitting_leaves_nothing_behind",
            quitting_leaves_nothing_behind,
        ),
        (
            "an_old_host_keeps_its_work_and_then_leaves",
            an_old_host_keeps_its_work_and_then_leaves,
        ),
        (
            "a_dead_host_falls_back_to_resuming",
            a_dead_host_falls_back_to_resuming,
        ),
        ("every_pair_of_conditions", every_pair_of_conditions),
        (
            "a_newer_app_server_takes_over_this_host",
            host::a_newer_app_server_takes_over_this_host,
        ),
        (
            "a_full_journal_makes_the_cli_wait",
            host::a_full_journal_makes_the_cli_wait,
        ),
        (
            "one_app_server_and_one_cli_at_a_time",
            host::one_app_server_and_one_cli_at_a_time,
        ),
        (
            "work_nobody_comes_back_for_is_let_go",
            host::work_nobody_comes_back_for_is_let_go,
        ),
        (
            "a_host_that_failed_to_start_is_tried_again",
            host::a_host_that_failed_to_start_is_tried_again,
        ),
    ];
    // 시험마다 홈 · 포트가 달라 같이 돌 수 있다
    let mut running = Vec::new();
    for (name, test) in tests {
        if !only.is_empty() && !only.iter().any(|o| name.contains(o.as_str())) {
            continue;
        }
        if listing {
            println!("{name}: test");
            continue;
        }
        running.push((
            name,
            std::thread::Builder::new()
                .name(name.into())
                .spawn(test)
                .unwrap(),
        ));
    }
    let failed: Vec<&str> = running
        .into_iter()
        .filter_map(|(name, t)| {
            let ok = t.join().is_ok();
            println!("test {name} ... {}", if ok { "ok" } else { "FAILED" });
            (!ok).then_some(name)
        })
        .collect();
    assert!(failed.is_empty(), "failed: {failed:?}");
}

const ENDS: [End; 2] = [End::Graceful, End::Killed];
const ENGINES: [&str; 2] = [bench::CLAUDE, bench::AGY];

/// ① ④ ⑤ 정상 종료 · 강제 종료 뒤에도 같은 CLI 가 빠짐없이 겹치지 않게 답한다.
fn answers_go_on_over_every_kind_of_restart() {
    let mut b = Bench::start();
    let rooms: Vec<_> = ENGINES
        .iter()
        .map(|m| {
            let r = b.room(m);
            b.send(&r, "@@lines 60 100");
            r
        })
        .collect();
    for r in &rooms {
        b.until("the answer started", || b.cli(r).is_some() && b.busy(r));
    }
    let before: Vec<_> = rooms.iter().map(|r| b.cli(r)).collect();
    for end in ENDS {
        std::thread::sleep(Duration::from_millis(700));
        b.end(end);
        std::thread::sleep(Duration::from_millis(700));
        b.boot();
        let now: Vec<_> = rooms.iter().map(|r| b.cli(r)).collect();
        assert_eq!(now, before, "{end:?}: the same CLI goes on");
    }
    for r in &rooms {
        b.until("the answer ended", || !b.busy(r) && b.turns(r) == 1);
        b.assert_whole(r, 1, 60);
        b.assert_untouched(r, &["@@lines 60 100"]);
    }
    // 다음 말도 같은 프로세스가 받는다
    b.send(&rooms[0], "@@lines 2 0");
    b.until("the next answer", || b.turns(&rooms[0]) == 2);
    assert_eq!(b.cli(&rooms[0]), before[0]);
    b.assert_whole(&rooms[0], 2, 2);
    assert_eq!(b.clis().len(), 2, "one CLI for each conversation");
}

/// ① ④ Run 도 `resumes` 없이 그대로 일한다.
fn runs_go_on_without_a_resume() {
    let mut b = Bench::start();
    let runs: Vec<_> = ENGINES
        .iter()
        .map(|m| b.run(m, "@@lines 110 100"))
        .collect();
    let before: Vec<_> = runs.iter().map(|(_, s)| b.cli(s)).collect();
    b.end(End::Killed);
    std::thread::sleep(Duration::from_millis(500));
    b.boot();
    // 복구는 켜고 3초 뒤에 돈다
    std::thread::sleep(Duration::from_secs(4));
    for ((run, session), cli) in runs.iter().zip(before) {
        let r = b.call("runs.get", json!({"run": run}));
        let r = if r["run"].is_object() { &r["run"] } else { &r };
        assert_eq!(r["state"], "planning", "{r}");
        assert_eq!(b.resumes(run), 0);
        assert_eq!(b.cli(session), cli);
        assert_eq!(b.autos(session), ["run_start"]);
    }
    // 턴이 끝나면 결과를 재촉하는 말이 붙으므로 위의 것을 모두 본 뒤에 기다린다
    for (_, session) in &runs {
        b.until("the run's turn is saved", || b.turns(session) >= 1);
        b.assert_whole(session, 1, 110);
    }
    assert_eq!(b.clis().len(), 2);
}

/// ② 꺼진 동안 온 승인 요청이 보이고, 답하면 그 CLI 가 이어 간다.
fn an_approval_asked_while_away_can_be_answered() {
    let mut b = Bench::start();
    let rooms: Vec<_> = ENGINES
        .iter()
        .map(|m| {
            let r = b.room(m);
            b.send(&r, "@@ask 1500");
            b.until("asked", || b.heard(&r) == 1);
            r
        })
        .collect();
    b.end(End::Graceful);
    std::thread::sleep(Duration::from_millis(2000));
    b.boot();
    for r in &rooms {
        b.until("the request is shown", || b.approvals(r).len() == 1);
        // 한 번 더 껐다 켜도 하나로 남는다
    }
    b.end(End::Killed);
    b.boot();
    for r in &rooms {
        let asked = b.approvals(r);
        assert_eq!(asked.len(), 1, "{asked:?}");
        b.call(
            "chat.approve",
            json!({"session": r, "request_id": asked[0], "allow": true}),
        );
        b.until("answered", || b.turns(r) == 1);
        assert!(b.texts(r).iter().any(|t| t == "asked and answered"));
        b.assert_untouched(r, &["@@ask 1500"]);
    }
    assert_eq!(b.allowed(), [true, true]);
}

/// ③ 꺼진 동안 턴이 끝나도 결과가 저장된다.
fn a_turn_that_ends_while_away_is_saved() {
    let mut b = Bench::start();
    let rooms: Vec<_> = ENGINES
        .iter()
        .map(|m| {
            let r = b.room(m);
            b.send(&r, "@@lines 10 100");
            b.until("asked", || b.heard(&r) == 1);
            r
        })
        .collect();
    b.end(End::Killed);
    std::thread::sleep(Duration::from_millis(2500));
    b.boot();
    for r in &rooms {
        b.until("saved", || b.turns(r) == 1 && !b.busy(r));
        b.assert_whole(r, 1, 10);
        b.assert_untouched(r, &["@@lines 10 100"]);
    }
}

/// 도구 사이에 쓴 글은 쓴 때의 자리에 하나씩 남는다: 답 도중에 보낸 말은 그 전의 글 뒤에 온다.
/// 앱 서버를 끄고 켜도 겹치거나 빠지지 않는다.
fn words_between_tools_are_kept_where_they_were_said() {
    let mut b = Bench::start();
    let r = b.room(bench::AGY);
    b.send(&r, "@@steps 40 100");
    b.until("some words are kept", || b.texts(&r).len() >= 5);
    b.send(&r, "@@lines 2 0");
    for end in ENDS {
        std::thread::sleep(Duration::from_millis(500));
        b.end(end);
        std::thread::sleep(Duration::from_millis(500));
        b.boot();
    }
    b.until("both answers ended", || b.turns(&r) == 2 && !b.busy(&r));
    b.assert_whole(&r, 1, 40);
    b.assert_whole(&r, 2, 2);
    let talk = b.talk(&r);
    let mine = talk.iter().rposition(|(role, _)| role == "user").unwrap();
    assert!((6..41).contains(&mine), "{talk:?}");
    let first = |t: &str| t.matches("turn 1 line").count();
    assert!(
        talk.iter().all(|(_, t)| first(t) <= 1),
        "one message for each step: {talk:?}"
    );
    assert_eq!(first(&talk[mine - 1].1), 1);
    b.assert_untouched(&r, &["@@steps 40 100", "@@lines 2 0"]);
}

/// ⑥ 멈추면 자식까지 끝나고, 멈춘 바로 뒤의 말에도 CLI 는 하나다.
fn stop_ends_the_cli_and_its_children() {
    let b = Bench::start();
    let r = b.room(bench::CLAUDE);
    b.send(&r, "@@child 100 100");
    b.until("the child started", || b.children().len() == 1);
    let old = b.cli(&r).unwrap();
    assert_eq!(b.call("chat.stop", json!({"session": r}))["stopped"], true);
    b.send(&r, "@@lines 3 0");
    b.until("the next answer", || b.turns(&r) == 1);
    assert!(
        !old.alive(),
        "the stopped CLI is gone before the next one starts"
    );
    b.until("the child ended", || !b.children()[0].alive());
    b.assert_whole(&r, 1, 3);
    // 틈을 주고 끝내는 OS 에서는 CLI 가 기록 파일에 남긴다 (`chat` 의 `cost_fake`)
    let told = tting_task_manager_platform::KILL_IS_ABRUPT;
    let cost = if told { fake::INTERRUPTED_COST } else { 0.0 };
    assert_eq!(b.cost(&r), cost, "the stopped turn is paid for");
    let tokens = if told { fake::INTERRUPTED_TOKENS } else { 0 };
    assert_eq!(b.tokens(&r), tokens, "and its tokens are counted");

    // 띄우는 사이에 멈춰도 답하는 중으로 남지 않는다. 남으면 다시 켤 때 멈춘 답을 이어 간다
    for _ in 0..12 {
        let r = b.room(bench::CLAUDE);
        let base = b.base();
        std::thread::scope(|s| {
            s.spawn(|| Bench::send_apart(base, &r, "@@lines 100 100"));
            // 멈출 것이 생기자마자 멈춘다
            while b.call("chat.stop", json!({"session": r}))["stopped"] != true {}
        });
        b.until("the stopped turn is over", || b.is_closed(&r));
    }
}

/// ⑥ 트레이의 「끝내기」는 CLI · 그 자식 · 호스트를 남기지 않는다. 다시 켜면 이어 간다.
fn quitting_leaves_nothing_behind() {
    let mut b = Bench::start();
    let r = b.room(bench::CLAUDE);
    b.send(&r, "@@child 100 100");
    b.until("the child started", || b.children().len() == 1);
    let cli = b.cli(&r).unwrap();
    let hosts = b.hosts();
    assert_eq!(hosts.len(), 1);
    b.end(End::Quit);
    for p in [&cli, &b.children()[0], &hosts[0]] {
        b.until("nothing is left", || !p.alive());
    }
    b.boot();
    b.until("the answer is resumed", || {
        b.autos(&r).contains(&"resume".to_string())
    });
    b.until("a new CLI", || b.cli(&r).is_some_and(|c| c != cli));

    // 맡은 일도 붙은 앱도 없으면 호스트는 스스로 끝난다
    b.call("chat.stop", json!({"session": r}));
    b.until("the CLI ended", || b.clis().iter().all(|c| !c.alive()));
    // 앱 서버가 그 끝을 처리하기 전에 꺼지면 호스트는 마지막 출력을 들고 기다린다
    b.until("the end is handled", || b.is_closed(&r));
    std::thread::sleep(Duration::from_millis(500));
    b.end(End::Graceful);
    b.until("the idle host left", || {
        b.hosts().iter().all(|h| !h.alive())
    });
}

/// ⑦ 새 판이 켜져도 옛 호스트는 맡은 일을 끝까지 하고, 새 대화는 새 호스트가 맡는다.
fn an_old_host_keeps_its_work_and_then_leaves() {
    let mut b = Bench::start();
    let old = b.room(bench::CLAUDE);
    b.send(&old, "@@lines 40 100");
    b.until("started", || b.cli(&old).is_some() && b.busy(&old));
    let (cli, first) = (b.cli(&old), b.hosts());
    b.end(End::Graceful);
    b.update_host();
    b.boot();
    assert_eq!(b.cli(&old), cli);
    let new = b.room(bench::AGY);
    b.send(&new, "@@lines 3 0");
    b.until("the new host answers", || b.turns(&new) == 1);
    assert_eq!(b.hosts().len(), 2, "the new CLI has a new host");
    b.until("the old work ended", || b.turns(&old) == 1);
    b.assert_whole(&old, 1, 40);
    b.assert_untouched(&old, &["@@lines 40 100"]);
    b.call("chat.stop", json!({"session": old}));
    b.until("the old host left", || !first[0].alive());
    assert!(b.busy(&new) || b.cli(&new).is_some());
}

/// ⑧ 호스트가 죽으면 남은 CLI 를 치우고 지금까지의 방식으로 이어 간다.
fn a_dead_host_falls_back_to_resuming() {
    let mut b = Bench::start();
    let r = b.room(bench::CLAUDE);
    b.send(&r, "@@lines 100 100");
    b.until("started", || b.cli(&r).is_some() && b.busy(&r));
    // 앱 서버가 살아 있을 때
    let first = b.cli(&r).unwrap();
    b.kill_hosts();
    b.until("resumed", || b.autos(&r) == ["resume"]);
    b.until("a new CLI", || b.cli(&r).is_some_and(|c| c != first));
    assert!(!first.alive(), "one CLI for a session");
    // 앱 서버도 꺼져 있을 때
    let second = b.cli(&r).unwrap();
    b.end(End::Killed);
    b.kill_hosts();
    b.boot();
    b.until("resumed again", || b.autos(&r) == ["resume", "resume"]);
    b.until("a new CLI again", || b.cli(&r).is_some_and(|c| c != second));
    assert!(!second.alive());
}

/// 변경 요인(끝내는 방법 · 엔진 · 대화 종류 · 꺼진 동안의 일 · 호스트 · 밀린 말)의 모든 두 값 짝.
/// `pairwise.mjs` 가 만든 조합이다. 끝내는 방법과 호스트가 같은 것은 한 서버에서 같이 본다.
fn every_pair_of_conditions() {
    let all: Vec<bench::Case> = serde_json::from_str(include_str!("pairs.json")).unwrap();
    let mut groups: Vec<((End, HostNow), Vec<bench::Case>)> = Vec::new();
    for c in all {
        match groups.iter_mut().find(|(k, _)| *k == (c.app_end, c.host)) {
            Some((_, g)) => g.push(c),
            None => groups.push(((c.app_end, c.host), vec![c])),
        }
    }
    let groups = groups.into_iter().map(|((end, host), cases)| {
        let name = format!("{end:?}-{host:?}");
        let run = move || one_group(end, host, &cases);
        std::thread::Builder::new().name(name).spawn(run).unwrap()
    });
    let ended: Vec<_> = groups.collect();
    let failed = ended.into_iter().filter_map(|t| t.join().err()).count();
    assert_eq!(failed, 0, "groups failed");
}

fn one_group(end: End, host: HostNow, cases: &[bench::Case]) {
    let mut b = Bench::start();
    let rooms: Vec<_> = cases.iter().map(|c| (c, b.begin(c))).collect();
    if end == End::MidLine {
        // 줄이 쏟아지는 가운데에서 끊는다
        std::thread::sleep(Duration::from_millis(130));
    }
    b.end(end);
    b.open_gate();
    for (c, room) in &rooms {
        b.leave_undelivered(c, room);
    }
    match host {
        HostNow::SameBuild => {}
        HostNow::OldBuild => b.update_host(),
        HostNow::Dead => b.kill_hosts(),
    }
    std::thread::sleep(Duration::from_millis(1200));
    b.boot();
    for (c, room) in &rooms {
        b.check(c, room);
    }
}
