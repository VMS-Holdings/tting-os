//! 앱 서버 없이 호스트에 바로 붙어 본다.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_cli_host::testing::TestHost;
use tting_task_manager_cli_host::{
    Attached, Conn, Entry, EntryKind, HostOptions, Hosts, PROTO, Spawn, Why, hosts_dir,
};
use tting_task_manager_platform::connect_local;

use crate::fake;

const S: &str = "S1";

fn wait<T>(f: impl Future<Output = T>) -> T {
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(async { tokio::time::timeout(Duration::from_secs(60), f).await })
        .expect("in time")
}

fn fake_claude(dir: &Path) -> Spawn {
    let mut env: Vec<(String, String)> = std::env::vars().collect();
    let log = dir.join("cli.log").to_string_lossy().into_owned();
    env.push((fake::LOG_ENV.into(), log));
    Spawn {
        id: S.into(),
        program: std::env::current_exe().unwrap().to_string_lossy().into(),
        args: vec!["--session-id".into(), "x".into()],
        env,
        cwd: dir.to_string_lossy().into(),
        info: json!({"launch": "L1"}),
        state: json!({"at": 0}),
        ..Default::default()
    }
}

fn say(c: &Conn, text: &str) {
    let line = json!({"type": "user", "message": {"content": text}}).to_string();
    c.write(S, line, json!({"prompt": 1}));
}

fn is_result(e: &Entry) -> bool {
    matches!(&e.kind, EntryKind::Out { line } if line.contains(r#""type":"result""#))
}

/// 줄에 적힌 글 가운데 `turn 1 line <n>` 의 번호.
fn numbers(entries: &[Entry]) -> Vec<usize> {
    let of = |e: &Entry| {
        let EntryKind::Out { line } = &e.kind else {
            return None;
        };
        let v: Value = serde_json::from_str(line).ok()?;
        let text = v["message"]["content"][0]["text"].as_str()?;
        text.strip_prefix("turn 1 line ")?.parse().ok()
    };
    entries.iter().filter_map(of).collect()
}

async fn end(c: &Conn, a: &mut Attached) -> Entry {
    c.kill(S, Duration::from_secs(5), Why::Stop);
    loop {
        let e = a.entries.recv().await.expect("the last entry");
        if matches!(e.kind, EntryKind::Exit(_)) {
            c.finish(S, e.n);
            return e;
        }
    }
}

/// ⑦ 규격이 하나 앞선 앱 서버도 지금 규격의 호스트에 붙어, 앞의 앱 서버가 맡긴 데서 이어 간다.
/// 함께 아는 규격이 없으면 붙지 않는다.
pub fn a_newer_app_server_takes_over_this_host() {
    let tmp = tempfile::tempdir().unwrap();
    let runtime = tmp.path().join("runtime");
    let bin = env!("CARGO_BIN_EXE_tting-task-manager-cli-host");
    wait(async {
        let hosts = Hosts::with_bin(runtime.clone(), Some(bin.into()));
        let now = hosts.current().await;
        let mut a = now.spawn(fake_claude(tmp.path())).await.unwrap();
        say(&now, "@@lines 40 25");
        let mut got = Vec::new();
        while got.len() < 20 {
            got.push(a.entries.recv().await.unwrap());
        }
        let kept = got[9].n;
        now.ack(S, kept, json!({"at": kept}));
        got.truncate(10);
        // 호스트는 밀려난 쪽의 말을 듣지 않는다. 맡긴 것이 닿은 뒤에 다음 앱 서버가 붙게 답을 한 번 받는다
        now.list().await.unwrap();
        now.close();

        let dir = std::fs::read_dir(hosts_dir(&runtime))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        let host: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("host.json")).unwrap()).unwrap();
        let endpoint = host["endpoint"].as_str().unwrap();
        let far = connect_local(endpoint).await.unwrap();
        assert!(Conn::open_as(far, PROTO + 1, PROTO + 2).await.is_err());

        let next = connect_local(endpoint).await.unwrap();
        let next = Conn::open_as(next, 1, PROTO + 1).await.unwrap();
        assert_eq!(next.proto, PROTO);
        let list = next.list().await.unwrap();
        assert_eq!((list.len(), &list[0].info), (1, &json!({"launch": "L1"})));
        let mut b = next.attach(S).await.unwrap();
        assert_eq!(
            (b.pid, b.acked, &b.state),
            (a.pid, kept, &json!({"at": kept}))
        );
        loop {
            let e = b.entries.recv().await.unwrap();
            let last = is_result(&e);
            got.push(e);
            if last {
                break;
            }
        }
        // `In` 은 보낸 쪽에 돌려주지 않으므로 앞부분에는 없다
        assert!(got.windows(2).all(|w| w[0].n < w[1].n));
        assert_eq!(numbers(&got), (1..=40).collect::<Vec<_>>());
        end(&next, &mut b).await;
        next.close();
    });
    tting_task_manager_cli_host::end_all(&runtime);
}

/// 보관 한도를 넘으면 버리지 않고 CLI 가 기다린다. 처리했다고 알리면 이어서 나온다.
pub fn a_full_journal_makes_the_cli_wait() {
    let tmp = tempfile::tempdir().unwrap();
    wait(async {
        let host = TestHost::new(HostOptions {
            keep_bytes: 4000,
            ..HostOptions::default()
        });
        let c = host.join().await;
        let mut a = c.spawn(fake_claude(tmp.path())).await.unwrap();
        // 운영체제의 파이프 버퍼보다 훨씬 많다
        say(&c, "@@lines 3000 0");
        // 느린 컴퓨터에서는 CLI 가 떠서 첫 줄을 내기까지가 `quiet` 보다 길다. 멈췄는지는 나오기 시작한 뒤에 잰다
        let probe = std::time::Instant::now();
        let mut got = vec![a.entries.recv().await.unwrap()];
        eprintln!("PROBE first line after {} ms", probe.elapsed().as_millis());
        let quiet = Duration::from_millis(1500);
        while let Ok(e) = tokio::time::timeout(quiet, a.entries.recv()).await {
            got.push(e.unwrap());
        }
        let size: usize = got
            .iter()
            .map(|e| match &e.kind {
                EntryKind::Out { line } => line.len(),
                _ => 0,
            })
            .sum();
        assert!((4000..5000).contains(&size), "kept {size} bytes");
        while !got.last().is_some_and(is_result) {
            c.ack(S, got.last().unwrap().n, Value::Null);
            got.push(a.entries.recv().await.unwrap());
        }
        assert_eq!(numbers(&got), (1..=3000).collect::<Vec<_>>());
        c.ack(S, got.last().unwrap().n, Value::Null);
        end(&c, &mut a).await;
    });
}

/// 뒤에 온 앱 서버가 이기고, 밀려난 쪽의 말은 CLI 에 닿지 않는다. 한 대화에 CLI 는 하나다.
pub fn one_app_server_and_one_cli_at_a_time() {
    let tmp = tempfile::tempdir().unwrap();
    wait(async {
        let host = TestHost::new(HostOptions::default());
        let old = host.join().await;
        let mut a = old.spawn(fake_claude(tmp.path())).await.unwrap();
        let twice = old.spawn(fake_claude(tmp.path())).await.unwrap_err();
        assert!(twice.text().contains("already has a CLI"), "{twice}");

        let new = host.join().await;
        assert!(a.entries.recv().await.is_none(), "the old side is let go");
        assert!(old.is_taken() && old.is_closed());
        say(&old, "@@lines 1 0");
        let mut b = new.attach(S).await.unwrap();
        assert_eq!((b.pid, b.head), (a.pid, 0), "nothing reached the CLI");
        say(&new, "@@lines 3 0");
        let mut got = Vec::new();
        while !got.last().is_some_and(is_result) {
            got.push(b.entries.recv().await.unwrap());
        }
        assert_eq!(numbers(&got), [1, 2, 3]);
        let exit = end(&new, &mut b).await;
        assert!(
            matches!(exit.kind, EntryKind::Exit(x) if x.why == Some(Why::Stop) && x.status.is_none())
        );
        assert!(
            new.list().await.unwrap().is_empty(),
            "an ended CLI is forgotten"
        );
        new.spawn(fake_claude(tmp.path()))
            .await
            .expect("the place is free again");
    });
}

/// 앱이 돌아오지 않으면: 끝난 CLI 의 결과도, 말없이 도는 CLI 도 한없이 들고 있지 않는다.
pub fn work_nobody_comes_back_for_is_let_go() {
    let tmp = tempfile::tempdir().unwrap();
    wait(async {
        let short = Duration::from_millis(600);
        let host = TestHost::new(HostOptions {
            linger: Duration::ZERO,
            abandoned: short,
            keep_ended: short,
            ..HostOptions::default()
        });
        assert!(!host.tidy(), "it waits for the app server that started it");
        let c = host.join().await;
        let a = c.spawn(fake_claude(tmp.path())).await.unwrap();
        let cli = crate::bench::Proc::now(a.pid);
        tokio::time::sleep(short * 2).await;
        assert!(!host.tidy(), "an attached app keeps everything");
        assert!(cli.alive());
        c.close();
        tokio::time::sleep(short / 2).await;
        assert!(!host.tidy());
        assert!(cli.alive(), "not yet");
        while !host.tidy() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!cli.alive());
    });
}

/// 호스트를 한 번 띄우지 못해도 그 CLI 는 돌고, 다음 CLI 부터는 다시 띄워 본다.
pub fn a_host_that_failed_to_start_is_tried_again() {
    let tmp = tempfile::tempdir().unwrap();
    let runtime = tmp.path().join("runtime");
    let bin = tmp.path().join("cli-host-bin");
    wait(async {
        let hosts = Hosts::with_bin(runtime.clone(), Some(bin.clone()));
        let first = hosts.current().await;
        assert_eq!(first.pid, std::process::id(), "inside this process");
        let mut a = first.spawn(fake_claude(tmp.path())).await.unwrap();

        std::fs::copy(env!("CARGO_BIN_EXE_tting-task-manager-cli-host"), &bin).unwrap();
        let next = hosts.current().await;
        assert_ne!(next.pid, std::process::id());
        assert_eq!(hosts.current().await.pid, next.pid, "one host is enough");
        end(&first, &mut a).await;
        hosts.release(&first);
        assert!(!next.is_closed());
        next.close();
    });
    tting_task_manager_cli_host::end_all(&runtime);
}
