//! 시험용 가짜 플러그인: hello 와 같은 규약(stdio JSON-RPC · `mcp` 인자면 stdio MCP)을 최소로 따른다.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

fn send(out: &mut impl Write, v: &Value) {
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

fn ask(
    out: &mut impl Write,
    lines: &mut impl Iterator<Item = String>,
    method: &str,
    params: Value,
) -> Value {
    send(
        out,
        &json!({"jsonrpc": "2.0", "id": "p:1", "method": method, "params": params}),
    );
    for l in lines {
        let v: Value = serde_json::from_str(&l).unwrap_or_default();
        if v["id"] == "p:1" {
            return v;
        }
    }
    Value::Null
}

/// 샌드박스 시험: 경로마다 읽기 · 쓰기, 주소 하나 연결, 자기 저장소에 한 줄 쓰기.
fn probe(a: &Value) -> Value {
    let paths = |k: &str| -> Vec<String> {
        a[k].as_array()
            .map(|v| {
                v.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    let read: Vec<bool> = paths("read")
        .iter()
        .map(|p| std::fs::read(p).is_ok() || std::fs::read_dir(p).is_ok())
        .collect();
    let write: Vec<bool> = paths("write")
        .iter()
        .map(|p| std::fs::write(p, "x").is_ok())
        .collect();
    let connect = a["connect"].as_str().map(|addr| {
        addr.parse()
            .ok()
            .and_then(|sa| {
                std::net::TcpStream::connect_timeout(&sa, std::time::Duration::from_secs(3)).ok()
            })
            .is_some()
    });
    let db = std::env::var("TTING_TASK_MANAGER_PLUGIN_DB").ok().map(|f| {
        let c = tting_task_manager_db::rusqlite::Connection::open(f).ok()?;
        c.execute("INSERT INTO notes (body) VALUES ('hi')", [])
            .ok()?;
        c.query_row("SELECT count(*) FROM notes", [], |r| r.get::<_, i64>(0))
            .ok()
    });
    json!({"read": read, "write": write, "connect": connect, "db": db})
}

/// 읽기 하나, `send` 만 승인을 받는 고치기 하나, 모양이 틀린 것 하나.
fn tools() -> Value {
    let id = json!({"type": "string"});
    json!([
        {"name": "fixture_orders", "description": "Orders.", "annotations": {"readOnlyHint": true},
         "inputSchema": {"type": "object", "properties": {"search": id}, "additionalProperties": false}},
        {"name": "edit_fixture_order", "description": "Changes an order.", "ask": ["send"],
         "inputSchema": {"type": "object", "properties": {"action": {"type": "string", "enum": ["note", "send"]}, "id": id}, "required": ["action"], "additionalProperties": false}},
        {"name": "Bad Name", "description": "x", "inputSchema": {"type": "object"}},
    ])
}

fn main() {
    // 시험 프로세스 대신 Windows AppContainer 를 띄워 준다 (sandbox::use_launcher)
    tting_task_manager_platform::sandbox::run_launcher_if_requested();
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines().map_while(Result::ok);
    let mut out = std::io::stdout().lock();
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        for l in lines.by_ref() {
            let v: Value = serde_json::from_str(&l).unwrap_or_default();
            if v["method"] == "tting_task_manager/secrets" {
                continue;
            }
            let Some(id) = v.get("id").cloned() else {
                continue;
            };
            let text = format!(
                "mcp {} {}",
                std::env::var("TTING_TASK_MANAGER_PLUGIN_ID").unwrap_or_default(),
                v["method"].as_str().unwrap_or_default()
            );
            send(
                &mut out,
                &json!({"jsonrpc": "2.0", "id": id, "result": {"text": text}}),
            );
        }
        return;
    }
    let mut config = json!({});
    while let Some(l) = lines.next() {
        let v: Value = serde_json::from_str(&l).unwrap_or_default();
        let Some(method) = v["method"].as_str() else {
            continue;
        };
        let id = v["id"].clone();
        let result = match method {
            "activate" => {
                config = v["params"]["host"]["config"].clone();
                json!({"methods": ["greet", "secret", "set_secret", "account", "run", "env", "host", "probe"], "tick": false, "page": true, "host": v["params"]["host"], "tools": tools()})
            }
            "tool" => json!({"summary": "done", "result": v["params"]}),
            "tool_card" if v["params"]["args"]["id"] == "gone" => {
                send(
                    &mut out,
                    &json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": "no such order"}}),
                );
                continue;
            }
            "tool_card" => {
                json!({"title": "Send it?", "rows": [{"label": "Order", "value": v["params"]["args"]["id"]}], "stamp": "s1"})
            }
            "call" => match v["params"]["method"].as_str() {
                Some("greet") => {
                    let g = config["greeting"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("Hello");
                    let name = v["params"]["args"]["name"].as_str().unwrap_or("everyone");
                    json!({"text": format!("{g}, {name}!")})
                }
                Some("secret") => {
                    let key = v["params"]["args"]["key"].clone();
                    ask(&mut out, &mut lines, "host.secret", json!({"key": key}))
                }
                Some("set_secret") => ask(
                    &mut out,
                    &mut lines,
                    "host.set_secret",
                    v["params"]["args"].clone(),
                ),
                Some("account") => ask(&mut out, &mut lines, "host.account", json!({})),
                Some("run") => {
                    let cmd = v["params"]["args"]["cmd"].clone();
                    ask(
                        &mut out,
                        &mut lines,
                        "host.run",
                        json!({"cmd": cmd, "args": []}),
                    )
                }
                Some("host") => ask(
                    &mut out,
                    &mut lines,
                    "host.call",
                    v["params"]["args"].clone(),
                ),
                Some("probe") => probe(&v["params"]["args"]),
                Some("env") => json!({
                    "id": std::env::var("TTING_TASK_MANAGER_PLUGIN_ID").ok(),
                    "lang": std::env::var("TTING_TASK_MANAGER_LANG").ok(),
                    "leak": std::env::var("TTING_TASK_MANAGER_FIXTURE_LEAK").ok(),
                }),
                _ => {
                    send(
                        &mut out,
                        &json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "nope"}}),
                    );
                    continue;
                }
            },
            "page" => json!({"status": 200, "html": "<p>page</p>"}),
            "config_changed" => {
                config = v["params"]["config"].clone();
                Value::Null
            }
            "dispose" => {
                send(
                    &mut out,
                    &json!({"jsonrpc": "2.0", "id": id, "result": null}),
                );
                return;
            }
            _ => Value::Null,
        };
        send(
            &mut out,
            &json!({"jsonrpc": "2.0", "id": id, "result": result}),
        );
    }
}
