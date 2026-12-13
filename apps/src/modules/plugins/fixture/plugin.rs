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

fn main() {
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines().map_while(Result::ok);
    let mut out = std::io::stdout().lock();
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        for l in lines.by_ref() {
            let v: Value = serde_json::from_str(&l).unwrap_or_default();
            if v["method"] == "tting_os/secrets" {
                continue;
            }
            let Some(id) = v.get("id").cloned() else {
                continue;
            };
            let text = format!(
                "mcp {} {}",
                std::env::var("TTING_OS_PLUGIN_ID").unwrap_or_default(),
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
                json!({"methods": ["greet", "secret", "run", "env", "host"], "tick": false, "page": true, "host": v["params"]["host"]})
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
                Some("run") => {
                    let cmd = v["params"]["args"]["cmd"].clone();
                    ask(
                        &mut out,
                        &mut lines,
                        "host.run",
                        json!({"cmd": cmd, "args": []}),
                    )
                }
                Some("env") => json!({
                    "id": std::env::var("TTING_OS_PLUGIN_ID").ok(),
                    "lang": std::env::var("TTING_OS_LANG").ok(),
                    "leak": std::env::var("TTING_OS_FIXTURE_LEAK").ok(),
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
