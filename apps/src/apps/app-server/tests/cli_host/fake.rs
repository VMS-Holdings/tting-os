//! 가짜 CLI. 이 시험 실행 파일이 `FAKE_CLI_LOG` 와 함께 뜨면 `claude -p` 나 `agy acp` 처럼 말한다.
//! 할 일은 말의 마지막 `@@` 뒤에 적는다: `@@lines <n> <간격 ms>` · `@@ask <쉼 ms>` · `@@exit <n> <간격 ms>` · `@@child <n> <간격 ms>` ·
//! `@@steps <n> <간격 ms>`(agy: 글마다 도구를 하나씩 쓴다),
//! 끝에 `gate` 를 붙이면 시험이 문을 열 때까지 기다린다.
//! 줄 번호가 붙은 글을 내므로 빠지거나 겹친 줄이 바로 보인다.

use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tting_task_manager_platform::process_mark;

pub const LOG_ENV: &str = "FAKE_CLI_LOG";
pub const CHILD_ENV: &str = "FAKE_CLI_CHILD";
/// 끊긴 턴까지의 비용.
pub const INTERRUPTED_COST: f64 = 0.25;
/// 끊긴 턴까지 쓴 토큰 (입력 · 출력 · 캐시 쓰기 · 캐시 읽기의 합).
pub const INTERRUPTED_TOKENS: i64 = 3 + 40 + 500 + 6000;
pub const ASK_TOOL: &str = "mcp__tting-task-manager__manage_task";

fn log(v: Value) {
    let path = std::env::var_os(LOG_ENV).expect("log path");
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    f.write_all(format!("{v}\n").as_bytes()).unwrap();
}

/// 이 프로세스의 일로 적는다. PID 는 끝난 뒤 다른 프로세스가 물려받으므로 시작한 때를 함께 적는다.
fn log_mine(mut v: Value) {
    static MARK: OnceLock<Option<String>> = OnceLock::new();
    let pid = std::process::id();
    v["pid"] = json!(pid);
    v["mark"] = json!(MARK.get_or_init(|| process_mark(pid)));
    log(v);
}

fn say(v: Value) {
    let mut out = std::io::stdout().lock();
    // 읽는 쪽이 사라지면 진짜 CLI 처럼 조용히 끝난다
    if writeln!(out, "{v}").and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

fn read() -> Value {
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(n) if n > 0 => serde_json::from_str(&line).unwrap(),
        _ => std::process::exit(0),
    }
}

/// 답하는 동안에도 턴을 끊으라는 말을 듣는다.
struct Said {
    lines: Receiver<Value>,
    held: VecDeque<Value>,
}

impl Said {
    fn listen() -> Self {
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for line in std::io::stdin().lines().map_while(Result::ok) {
                let _ = tx.send(serde_json::from_str(&line).unwrap());
            }
        });
        Self {
            lines,
            held: VecDeque::new(),
        }
    }

    fn next(&mut self) -> Value {
        self.held
            .pop_front()
            .or_else(|| self.lines.recv().ok())
            .unwrap_or_else(|| std::process::exit(0))
    }

    /// `ms` 만큼 쉰다. 그 사이 끊으라고 하면 `true`.
    fn interrupted_within(&mut self, ms: u64) -> bool {
        let until = Instant::now() + Duration::from_millis(ms);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(v) if v["request"]["subtype"] == "interrupt" => return true,
                Ok(v) => self.held.push_back(v),
                Err(RecvTimeoutError::Timeout) => return false,
                Err(RecvTimeoutError::Disconnected) => {
                    std::thread::sleep(left);
                    return false;
                }
            }
        }
    }
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// 마지막 `@@` 뒤의 낱말들. 앱이 규칙 · 첨부 목록을 앞뒤에 붙여도 찾는다.
fn order(text: &str) -> Vec<String> {
    let at = text.rfind("@@").map_or("", |i| &text[i + 2..]);
    let line = at.lines().next().unwrap_or("");
    line.split_whitespace().map(String::from).collect()
}

fn num(order: &[String], i: usize) -> u64 {
    order.get(i).and_then(|s| s.parse().ok()).unwrap_or(0)
}

pub fn gate(log: &std::path::Path) -> std::path::PathBuf {
    log.with_extension("go")
}

/// 끝에 `gate` 가 적힌 일은 시험이 문을 연 뒤에 한다.
fn wait_gate(order: &[String]) {
    let log = std::env::var_os(LOG_ENV).expect("log path");
    while order.last().is_some_and(|w| w == "gate") && !gate(log.as_ref()).exists() {
        pause(20);
    }
}

/// 끝낼 때 함께 끝나야 하는 자식.
fn spawn_child() -> std::process::Child {
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .env(CHILD_ENV, "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    log(json!({"child": child.id(), "mark": process_mark(child.id())}));
    child
}

pub fn main() -> ! {
    if std::env::var_os(CHILD_ENV).is_some() {
        pause(120_000);
        std::process::exit(0);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let resumed = after("--resume");
    let sid = resumed.clone().or_else(|| after("--session-id"));
    let mcp = after("--mcp-config");
    let agy = args.first().is_some_and(|a| a == "acp");
    log_mine(json!({"agy": agy, "session": sid, "resumed": resumed.is_some(), "mcp": mcp}));
    if agy {
        acp()
    } else {
        claude(&sid.unwrap_or_default())
    }
}

fn claude(sid: &str) -> ! {
    let text = |t: &str| json!({"type":"assistant","message":{"content":[{"type":"text","text":t}]},"parent_tool_use_id":null});
    let result = |t: &str| json!({"type":"result","subtype":"success","is_error":false,"result":t,"total_cost_usd":0.0});
    let mut turn = 0;
    let mut children = Vec::new();
    let mut stdin = Said::listen();
    'turns: loop {
        let inp = stdin.next();
        if inp["type"] != "user" {
            continue;
        }
        turn += 1;
        let said = inp["message"]["content"].as_str().unwrap_or("").to_string();
        log_mine(json!({"said": said}));
        say(json!({"type":"system","subtype":"init","session_id":sid}));
        let o = order(&said);
        wait_gate(&o);
        match o.first().map(String::as_str) {
            Some("ask") => {
                let input = json!({"action": "merge", "ref": "#T1"});
                pause(num(&o, 1));
                say(
                    json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":format!("t{turn}"),"name":ASK_TOOL,"input":input}]},"parent_tool_use_id":null}),
                );
                say(
                    json!({"type":"control_request","request_id":format!("r{turn}"),"request":{"subtype":"can_use_tool","tool_name":ASK_TOOL,"input":input,"tool_use_id":format!("t{turn}")}}),
                );
                let ok = stdin.next()["response"]["response"]["behavior"] == "allow";
                log_mine(json!({"allowed": ok}));
                say(
                    json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":format!("t{turn}"),"content":"sent","is_error":!ok}]},"parent_tool_use_id":null}),
                );
                say(text("asked and answered"));
            }
            Some(w) => {
                if w == "child" {
                    children.push(spawn_child());
                }
                // 멈출 일의 글은 다음 답의 줄과 섞이지 않게 다르게 쓴다
                let what = if w == "child" { "working" } else { "line" };
                for i in 1..=num(&o, 1) {
                    say(
                        json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":format!("line {i}")}},"parent_tool_use_id":null}),
                    );
                    say(text(&format!("turn {turn} {what} {i}")));
                    if stdin.interrupted_within(num(&o, 2)) {
                        say(
                            json!({"type":"result","subtype":"error_during_execution","is_error":true,"total_cost_usd":INTERRUPTED_COST,
                                "model_usage_since_last_result":{"fake":{"inputTokens":3,"outputTokens":40,"cacheCreationInputTokens":500,"cacheReadInputTokens":6000}}}),
                        );
                        continue 'turns;
                    }
                }
                if w == "exit" {
                    eprintln!("fake cli gave up");
                    std::process::exit(3);
                }
            }
            None => say(text("plain answer")),
        }
        say(result("done"));
    }
}

fn acp() -> ! {
    let chunk = |t: &str| json!({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":t}}}});
    let mut turn = 0;
    loop {
        let inp = read();
        let id = inp["id"].clone();
        let reply = |v: Value| say(json!({"jsonrpc":"2.0","id":id,"result":v}));
        match inp["method"].as_str() {
            Some("initialize") => {
                reply(json!({"agentCapabilities":{"promptCapabilities":{"image":false}}}))
            }
            Some("session/new") => {
                reply(json!({"sessionId": format!("agy-{}", std::process::id())}))
            }
            Some("session/prompt") => {
                turn += 1;
                let said = inp["params"]["prompt"][0]["text"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                log_mine(json!({"said": said}));
                let o = order(&said);
                wait_gate(&o);
                match o.first().map(String::as_str) {
                    Some("ask") => {
                        pause(num(&o, 1));
                        let input = json!({"action": "merge", "ref": "#T1"});
                        let call = json!({"toolCallId":format!("t{turn}"),"name":"call_mcp_tool","args":{"ServerName":"tting-task-manager","ToolName":"manage_task","Arguments":input}});
                        let mut started = call.clone();
                        started["sessionUpdate"] = json!("tool_call");
                        say(
                            json!({"jsonrpc":"2.0","method":"session/update","params":{"update":started}}),
                        );
                        say(
                            json!({"jsonrpc":"2.0","id":format!("r{turn}"),"method":"session/request_permission","params":{"toolCall":call,"options":[{"optionId":"allow","kind":"allow_once"},{"optionId":"deny","kind":"reject_once"}]}}),
                        );
                        let ok = read()["result"]["outcome"]["optionId"] == "allow";
                        log_mine(json!({"allowed": ok}));
                        started["sessionUpdate"] = json!("tool_call_update");
                        started["status"] = json!(if ok { "completed" } else { "failed" });
                        say(
                            json!({"jsonrpc":"2.0","method":"session/update","params":{"update":started}}),
                        );
                        say(chunk("asked and answered"));
                    }
                    Some(w) => {
                        for i in 1..=num(&o, 1) {
                            // 글은 조각으로 온다
                            say(chunk(&format!("[turn {turn} ")));
                            say(chunk(&format!("line {i}]")));
                            // 같은 부름이 이어지면 앱이 멈춘다: 부를 때마다 다른 파일을 본다
                            if w == "steps" {
                                for (kind, status) in
                                    [("tool_call", "pending"), ("tool_call_update", "completed")]
                                {
                                    say(
                                        json!({"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":kind,"status":status,"toolCallId":format!("s{turn}-{i}"),"name":"view_file","args":{"AbsolutePath":format!("/{i}")}}}}),
                                    );
                                }
                            }
                            pause(num(&o, 2));
                        }
                        if w == "exit" {
                            std::process::exit(3);
                        }
                    }
                    None => say(chunk("plain answer")),
                }
                reply(json!({"stopReason":"end_turn"}));
            }
            _ => reply(json!({})),
        }
    }
}
