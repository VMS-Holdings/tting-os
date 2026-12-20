//! 「스킬」 화면 RPC 통합 시험 — 임시 홈에 네 에이전트의 폴더 · 설정 · 기록을 만들어 놓고 본다.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{Duration, SecondsFormat, Utc};
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio::sync::broadcast::Receiver;
use tting_task_manager_base::AppResult;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_base::time::local;
use tting_task_manager_mcp::{ToolCtx, ToolRegistry};
use tting_task_manager_model::{JsonModel, ModelCall, ModelOutput};
use tting_task_manager_server_kit::{Rpc, ServerEvent, as_screen};
use tting_task_manager_skillhub::{Homes, Outside, hub_with};
use tting_task_manager_testkit::TestCtx;

/// 가짜 판정 모델. 부른 (system, input, language) 을 남기고, `gate` 가 있으면 풀어 줄 때까지 답하지 않는다.
#[derive(Default)]
struct FakeModel {
    calls: Arc<Mutex<Vec<(String, String, String)>>>,
    gate: Option<Gate>,
}

#[derive(Clone, Default)]
struct Gate {
    entered: Arc<Notify>,
    release: Arc<Notify>,
}

#[async_trait::async_trait]
impl JsonModel for FakeModel {
    async fn run(&self, c: ModelCall<'_>) -> AppResult<ModelOutput> {
        assert_eq!(c.schema["required"][0], "score");
        self.calls.lock().unwrap().push((
            c.system.to_string(),
            c.input.to_string(),
            c.language.to_string(),
        ));
        if let Some(gate) = &self.gate {
            gate.entered.notify_one();
            gate.release.notified().await;
        }
        Ok(ModelOutput {
            value: json!({
                "score": 82, "summary": "쓸 만하다",
                "strengths": ["언제 쓰는지 분명하다"], "improvements": ["예시를 더한다"]
            }),
            cost_usd: 0.0,
            engine: Engine::Claude,
        })
    }
}

fn write(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn skill(root: &Path, name: &str, description: &str) -> PathBuf {
    let dir = root.join(name);
    write(
        &dir.join("SKILL.md"),
        &format!(
            "---\nname: {name}\ndescription: {description}\n---\n# {name}\n\n{}\nRun `scripts/run.sh` first.\n",
            "Follow these steps in order. ".repeat(12)
        ),
    );
    write(&dir.join("scripts/run.sh"), "echo run");
    dir
}

const WHEN: &str = "Keeps meeting notes in one format. Use when the user asks to tidy notes.";

fn stamp(minutes_ago: i64) -> String {
    (Utc::now() - Duration::minutes(minutes_ago)).to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn assistant(id: &str, attribution: &str, block: Value, usage: Value) -> String {
    let mut line = json!({
        "type": "assistant", "timestamp": stamp(60), "uuid": "u",
        "message": {"id": id, "role": "assistant", "content": [block], "usage": usage}
    });
    if let Some((k, v)) = attribution.split_once('=') {
        line[k] = json!(v);
    }
    line.to_string()
}

fn tool_use(id: &str, name: &str, input: Value) -> Value {
    json!({"type": "tool_use", "id": id, "name": name, "input": input})
}

struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn claude(&self) -> PathBuf {
        self.path().join(".claude")
    }

    /// Claude: 사용자 스킬 · 플러그인 모양 폴더 · 설치한 플러그인 · 동기화 세대 · 프로젝트 스킬 · 설정 · 기록.
    fn with_claude(self) -> Self {
        let claude = self.claude();
        let skills = claude.join("skills");
        let notes = skill(&skills, "notes", WHEN);
        write(&notes.join(".DS_Store"), "junk");
        write(&notes.join("references/keys.md"), "SECRET-IN-BUNDLED-FILE");
        let text = std::fs::read_to_string(notes.join("SKILL.md")).unwrap();
        write(
            &notes.join("SKILL.md"),
            &format!("{text}Log in with password: SECRET-IN-SKILL-TEXT\n"),
        );
        skill(&skills.join(".trash"), "old", WHEN);
        write(&skills.join("toolbox/plugin.json"), r#"{"name":"toolbox"}"#);
        skill(&skills.join("toolbox/skills"), "lint", WHEN);
        skill(&skills.join("synced/acct-1"), "pdf", WHEN);

        let plugins = claude.join("plugins");
        let design = plugins.join("cache/market/design/1.0.0");
        skill(&design.join("skills"), "research-synthesis", WHEN);
        let off = plugins.join("cache/market/off/0.1.0");
        skill(&off.join("skills"), "thing", WHEN);
        write(
            &plugins.join("installed_plugins.json"),
            &json!({"version": 2, "plugins": {
                "design@market": [{"scope": "user", "installPath": design}],
                "off@market": {"scope": "user", "installPath": off}
            }})
            .to_string(),
        );
        write(
            &claude.join("settings.json"),
            r#"{"enabledPlugins": {"design@market": true, "off@market": false}, "env": {"X": "SECRET-SETTINGS"}}"#,
        );
        let synced = plugins.join("synced/acct-1");
        for (dir, description, in_use) in [
            (
                "engineering",
                "generation one. Use when debugging a failing build or test.",
                false,
            ),
            (
                "engineering~g2",
                "generation two. Use when debugging a failing build or test.",
                true,
            ),
            (
                "engineering~g5",
                "generation five. Use when debugging a failing build or test.",
                false,
            ),
        ] {
            write(
                &synced.join(dir).join(".claude-plugin/plugin.json"),
                r#"{"name":"engineering"}"#,
            );
            skill(&synced.join(dir).join("skills"), "debug", description);
            if in_use {
                write(&synced.join(dir).join(".in_use"), "");
            }
        }
        write(
            &synced.join("7f3c2a10-uuid/.claude-plugin/plugin.json"),
            r#"{"name":"data"}"#,
        );
        skill(&synced.join("7f3c2a10-uuid/skills"), "analyze", WHEN);
        write(
            &design.join(".mcp.json"),
            r#"{"figma": {"type": "http", "url": "https://mcp.figma.example/SECRET-PLUGIN-PATH", "headers": {"X": "SECRET-PLUGIN-HEADER"}},
                "google calendar": {"url": "https://cal.example.com/mcp"}, "note": {"about": "not a server"}}"#,
        );
        write(
            &off.join(".mcp.json"),
            r#"{"mcpServers": {"idle": {"command": "npx", "args": ["SECRET-PLUGIN-ARG"]}}}"#,
        );
        write(
            &synced.join("engineering~g2/.claude-plugin/plugin.json"),
            r#"{"name":"engineering", "mcpServers": "./servers.json"}"#,
        );
        write(
            &synced.join("engineering~g2/servers.json"),
            r#"{"mcpServers": {"pager": {"command": "pager-mcp"}}}"#,
        );
        write(
            &synced.join("engineering~g5/.mcp.json"),
            r#"{"mcpServers": {"old-generation": {"command": "x"}}}"#,
        );
        write(
            &claude.join("mcp-needs-auth-cache.json"),
            r#"{"plugin:design:google calendar": {"timestamp": 1}, "claude.ai Notion": {"timestamp": 1}}"#,
        );

        let web = self.path().join("projects/web");
        skill(&web.join(".claude/skills"), "deploy", WHEN);
        skill(
            &web.join(".claude/skills"),
            "notes",
            "the project copy loses to the user one",
        );
        write(
            &web.join(".mcp.json"),
            r#"{"mcpServers": {
                "web-docs": {"type": "http", "url": "https://docs.example.org/SECRET-MCPJSON-PATH", "headers": {"X": "SECRET-MCPJSON-HEADER"}},
                "web-db": {"command": "other-bin"}
            }}"#,
        );
        write(
            &self.path().join(".claude.json"),
            &json!({
                "oauthAccount": {"emailAddress": "SECRET-ACCOUNT"},
                "claudeAiMcpEverConnected": ["claude.ai Linear", "claude.ai Notion"],
                "mcpServers": {
                    "local-tools": {"command": "/opt/tools/bin/server-bin", "args": ["--api-key", "SECRET-ARG"], "env": {"TOKEN": "SECRET-ENV"}},
                    "remote api": {"type": "http", "url": "https://SECRET-USER:pw@mcp.example.com/v1/SECRET-PATH?key=SECRET-QUERY", "headers": {"Authorization": "Bearer SECRET-HEADER"}}
                },
                "projects": {
                    web.to_string_lossy(): {"mcpServers": {"web-db": {"command": "npx", "args": ["SECRET-PROJECT-ARG"]}}, "history": ["SECRET-HISTORY"]},
                    self.path().join("gone").to_string_lossy(): {}
                },
                "skillUsage": {
                    "notes": {"usageCount": 12, "lastUsedAt": Utc::now().timestamp_millis()},
                    "update-config": {"usageCount": 3, "lastUsedAt": 1_700_000_000_000_i64}
                }
            })
            .to_string(),
        );

        let usage = json!({"input_tokens": 100, "output_tokens": 20, "cache_creation_input_tokens": 30, "cache_read_input_tokens": 4000});
        let small = json!({"input_tokens": 7, "output_tokens": 1, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 50});
        let lines = [
            assistant("m1", "attributionSkill=notes", json!({"type": "text", "text": "SECRET-TRANSCRIPT-TEXT"}), usage.clone()),
            assistant("m1", "attributionSkill=notes", tool_use("t1", "Skill", json!({"skill": "notes", "args": "SECRET-SKILL-ARGS"})), usage.clone()),
            assistant("m2", "attributionMcpServer=claude.ai Linear", tool_use("t2", "mcp__claude_ai_Linear__list_issues", json!({"query": "SECRET-MCP-INPUT"})), small.clone()),
            assistant("m3", "attributionMcpServer=local-tools", tool_use("t3", "mcp__local-tools__run", json!({})), small.clone()),
            json!({"type": "user", "timestamp": stamp(59), "message": {"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": "t2", "content": "0123456789"}
            ]}, "toolUseResult": "SECRET-RESULT"})
            .to_string(),
            assistant("m4", "attributionSkill=update-config", tool_use("t4", "Skill", json!({"skill": "update-config"})), small.clone()),
            json!({"type": "user", "timestamp": stamp(58), "message": {"role": "user", "content": "SECRET-PROMPT"}}).to_string(),
        ];
        let project = claude.join("projects/-tmp-web");
        write(&project.join("s1.jsonl"), &(lines.join("\n") + "\n"));
        write(
            &project.join("s1/tool-results/out.jsonl"),
            &(lines[1].clone() + "\n"),
        );
        write(
            &project.join("s1/subagents/workflows/run-1/agent-1.jsonl"),
            &(assistant(
                "m9",
                "",
                tool_use("t9", "Skill", json!({"skill": "design:research-synthesis"})),
                small,
            ) + "\n"),
        );
        self
    }

    fn with_shared(self) -> Self {
        let shared = self.path().join(".agents/skills");
        skill(&shared, "shared-one", WHEN);
        skill(&shared, "demo-shared", WHEN);
        self
    }

    fn with_antigravity(self) -> Self {
        let gemini = self.path().join(".gemini");
        let config = gemini.join("config");
        skill(&config.join("skills"), "agy-own", WHEN);
        skill(&config.join("skills"), "agy-off", WHEN);
        write(&config.join("skills.json"), r#"{"exclude": ["agy-off"]}"#);
        write(
            &config.join("config.json"),
            r#"{"plugins": ["kit"], "theme": "dark"}"#,
        );
        skill(&config.join("plugins/kit/skills"), "build", WHEN);
        skill(&config.join("plugins/idle/skills"), "rest", WHEN);
        skill(
            &gemini.join("antigravity-cli/builtin/skills"),
            "planner",
            WHEN,
        );
        skill(
            &gemini.join("antigravity-cli/builtin/contrib/skills"),
            "extra",
            WHEN,
        );
        write(
            &config.join("mcp_config.json"),
            r#"{"mcpServers": {
                "files": {"command": "node", "args": ["SECRET-AGY-ARG"], "env": {"K": "SECRET-AGY-ENV"}},
                "cloud": {"serverUrl": "https://agy.example.net/SECRET-AGY-PATH", "disabled": true}
            }}"#,
        );
        let shared = self.path().join(".agents/skills/shared-one/SKILL.md");
        let turn = json!({"type": "PLANNER_RESPONSE", "created_at": stamp(30), "tool_calls": [
            {"name": "read_file", "args": {"Path": shared}},
            {"name": "call_mcp_tool", "args": {"ServerName": "files", "ToolName": "list", "Arguments": {"q": "SECRET-AGY-INPUT"}}}
        ]});
        let logs = gemini.join("antigravity-cli/brain/conv-1/.system_generated/logs");
        write(
            &logs.join("transcript_full.jsonl"),
            &format!(
                "{}\n{turn}\n",
                json!({"type": "USER_INPUT", "created_at": stamp(31), "text": "SECRET-AGY-PROMPT"})
            ),
        );
        write(&logs.join("transcript.jsonl"), &format!("{turn}\n{turn}\n"));
        self
    }

    fn with_codex(self) -> Self {
        let codex = self.path().join(".codex");
        write(
            &codex.join("config.toml"),
            r#"model = "gpt-5"

[mcp_servers.demo]
command = "/usr/local/bin/demo-server"
args = ["--token", "SECRET-CODEX-ARG"]

[mcp_servers.demo.env]
API_KEY = "SECRET-CODEX-ENV"

[mcp_servers.remote]
url = "https://codex.example.org/mcp/SECRET-CODEX-PATH"
enabled = false

[[skills.config]]
name = "codex-off"
enabled = false
"#,
        );
        skill(&codex.join("skills"), "codex-own", WHEN);
        skill(&codex.join("skills"), "codex-off", WHEN);
        skill(&codex.join("skills/.system"), "sys-skill", WHEN);
        write(
            &codex.join("sessions/2026/12/16/rollout-2026-12-16T15-22-57-01a27d84.jsonl"),
            include_str!("fixtures/codex-rollout.jsonl"),
        );
        write(
            &codex.join("sessions/2026/12/16/rollout-old.jsonl.zst"),
            "not read",
        );
        self
    }

    fn with_grok(self) -> Self {
        let grok = self.path().join(".grok");
        write(
            &grok.join("config.toml"),
            r#"[skills]
disabled = ["shared-one"]

[mcp_servers.demo]
command = "demo-server"
args = ["SECRET-GROK-ARG"]
"#,
        );
        skill(&grok.join("skills"), "demo-grok", WHEN);
        let session = grok.join("sessions/%2Ftmp%2Fweb/01a27d87");
        write(
            &session.join("updates.jsonl"),
            include_str!("fixtures/grok-updates.jsonl"),
        );
        write(
            &session.join("chat_history.jsonl"),
            include_str!("fixtures/grok-chat-history.jsonl"),
        );
        write(&session.join("prompt_history.jsonl"), "{}\n");
        self
    }
}

struct Rig {
    home: Home,
    t: TestCtx,
    rpc: Rpc,
    events: Receiver<ServerEvent>,
    model: Arc<Mutex<Vec<(String, String, String)>>>,
    /// 폴더 열기가 받은 경로. 시험에서는 창을 띄우지 않는다.
    opened: Arc<Mutex<Vec<PathBuf>>>,
}

impl Rig {
    async fn new(home: Home) -> Self {
        Self::with_model(home, FakeModel::default()).await
    }

    async fn with_model(home: Home, model: FakeModel) -> Self {
        let t = TestCtx::sqlite("language: ko\n").await;
        let calls = model.calls.clone();
        let opened: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let seen = opened.clone();
        let out = Outside {
            homes: Homes::at(home.path()),
            model: Arc::new(model),
            reveal: Arc::new(move |p: &Path| {
                seen.lock().unwrap().push(p.to_path_buf());
                Ok(())
            }),
            cli: home.path().join("app/tting-task-manager"),
        };
        hub_with(&t.ctx, out);
        Self {
            rpc: tting_task_manager_skillhub::rpc(t.ctx.clone()),
            events: t.ctx.events.subscribe(),
            home,
            t,
            model: calls,
            opened,
        }
    }

    async fn call(&self, method: &str, args: Value) -> AppResult<Value> {
        as_screen(self.rpc.call(&format!("skillhub.{method}"), args)).await
    }

    async fn ok(&self, method: &str, args: Value) -> Value {
        self.call(method, args).await.unwrap()
    }

    /// 돌고 있는 기록 읽기가 끝난 뒤의 overview.
    async fn settled(&mut self) -> Value {
        loop {
            let ev = self.events.recv().await.unwrap();
            if ev.kind == "changed" && ev.data["scope"] == "skillhub" {
                let o = self.ok("overview", json!({})).await;
                if o["scan"]["running"] == false {
                    return o;
                }
            }
        }
    }

    /// 지금 기록을 끝까지 다시 읽힌 뒤의 overview.
    async fn overview(&mut self) -> Value {
        while self.events.try_recv().is_ok() {}
        let scan = self.ok("rescan", json!({})).await;
        assert_eq!(scan["running"], true);
        self.settled().await
    }

    fn library(&self) -> PathBuf {
        self.t.paths().skill_library_dir()
    }

    fn removed(&self, bucket: &str) -> usize {
        std::fs::read_dir(self.library().join(".removed").join(bucket))
            .map(|rd| rd.count())
            .unwrap_or(0)
    }
}

fn row<'a>(rows: &'a Value, key: &str) -> &'a Value {
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == key || r["name"] == key)
        .unwrap_or_else(|| panic!("{key} missing in {rows}"))
}

fn keys(rows: &Value, provider: &str) -> Vec<String> {
    rows.as_array()
        .unwrap()
        .iter()
        .filter(|r| r["provider"] == provider)
        .map(|r| r["key"].as_str().unwrap().to_string())
        .collect()
}

fn no_secrets(what: &str, v: &Value) {
    let text = v.to_string();
    assert!(!text.contains("SECRET"), "{what} leaks: {text}");
}

#[tokio::test]
async fn reads_every_agent_and_moves_skills_through_the_library() {
    let home = Home {
        dir: tempfile::tempdir().unwrap(),
    }
    .with_claude()
    .with_shared()
    .with_antigravity()
    .with_codex();
    write(&home.path().join(".grok/hooks.json"), "{}");
    write(
        &home.path().join(".grok/config.toml"),
        "[mcp_servers.x]\ncommand = \"x\"\n",
    );
    let mut rig = Rig::new(home).await;

    let first = rig.ok("overview", json!({})).await;
    assert_eq!(
        first["scan"]["running"], true,
        "the first overview starts a scan"
    );
    assert_eq!(first["scan"]["scanned_at"], Value::Null);
    let o = rig.settled().await;
    assert!(o["scan"]["scanned_at"].is_string());
    no_secrets("overview", &o);

    let providers = &o["providers"];
    assert_eq!(
        providers
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["claude", "agy", "codex", "grok", "gemini", "cursor"]
    );
    assert_eq!(
        providers[0],
        json!({"id": "claude", "installed": true, "skills_dir": "~/.claude/skills", "usage": "logs", "token_usage": true})
    );
    assert_eq!(
        providers[1],
        json!({"id": "agy", "installed": true, "skills_dir": "~/.gemini/config/skills", "usage": "logs", "token_usage": false})
    );
    assert_eq!(
        providers[2],
        json!({"id": "codex", "installed": true, "skills_dir": "~/.agents/skills", "usage": "logs", "token_usage": false})
    );
    assert_eq!(
        providers[3],
        json!({"id": "grok", "installed": false, "skills_dir": null, "usage": "logs", "token_usage": false})
    );
    assert_eq!(
        o["scan"]["files"], 4,
        "two Claude files, one Antigravity, one Codex"
    );

    let skills = &o["skills"];
    assert_eq!(
        keys(skills, "claude"),
        [
            "claude:anthropic-skills:pdf",
            "claude:data:analyze",
            "claude:deploy",
            "claude:design:research-synthesis",
            "claude:engineering:debug",
            "claude:notes",
            "claude:off:thing",
            "claude:toolbox:lint",
            "claude:update-config",
        ]
    );
    let notes = row(skills, "claude:notes");
    assert_eq!(
        (
            &notes["source"],
            &notes["origin"],
            &notes["removable"],
            &notes["enabled"]
        ),
        (&json!("user"), &Value::Null, &json!(true), &json!(true))
    );
    assert_eq!(
        (&notes["path"], &notes["dir"]),
        (&json!("~/.claude/skills/notes"), &json!("~/.claude/skills"))
    );
    assert_eq!(
        (&notes["name"], &notes["description"]),
        (&json!("notes"), &json!(WHEN))
    );
    assert_eq!(
        (&notes["files"], &notes["score"], &notes["saved"]),
        (&json!(3), &json!(100), &Value::Null)
    );
    assert!(notes["lines"].as_i64().unwrap() >= 4);
    assert_eq!(
        notes["load_tokens"]["description"],
        (WHEN.chars().count() as u64).div_ceil(4)
    );
    let usage = &notes["usage"];
    assert_eq!(
        (
            &usage["calls"],
            &usage["calls_30d"],
            &usage["lifetime_calls"]
        ),
        (&json!(1), &json!(1), &json!(12))
    );
    assert_eq!(
        (&usage["tokens"], &usage["cache_read"]),
        (&json!(150), &json!(4000)),
        "three lines of one message"
    );
    assert!(
        usage["last_used"].as_str().unwrap() > stamp(5).as_str(),
        "the agent's own counter is newer"
    );

    let lint = row(skills, "claude:toolbox:lint");
    assert_eq!(
        (&lint["source"], &lint["origin"], &lint["removable"]),
        (&json!("user"), &json!("toolbox"), &json!(false))
    );
    assert_eq!(lint["dir"], "~/.claude/skills/toolbox/skills");
    assert_eq!(
        row(skills, "claude:anthropic-skills:pdf")["source"],
        "synced"
    );
    let design = row(skills, "claude:design:research-synthesis");
    assert_eq!(
        (&design["source"], &design["origin"], &design["enabled"]),
        (&json!("plugin"), &json!("design"), &json!(true))
    );
    assert_eq!(design["usage"]["calls"], 1, "calls inside subagents count");
    assert_eq!(row(skills, "claude:off:thing")["enabled"], false);
    let debug = row(skills, "claude:engineering:debug");
    assert_eq!(debug["source"], "synced");
    assert!(
        debug["description"]
            .as_str()
            .unwrap()
            .starts_with("generation two"),
        "the generation in use"
    );
    assert!(
        debug["dir"]
            .as_str()
            .unwrap()
            .ends_with("/engineering~g2/skills")
    );
    assert_eq!(row(skills, "claude:data:analyze")["origin"], "data");
    let deploy = row(skills, "claude:deploy");
    assert_eq!(
        (&deploy["source"], &deploy["origin"]),
        (&json!("project"), &json!("web"))
    );
    let bundled = row(skills, "claude:update-config");
    assert_eq!(
        (
            &bundled["source"],
            &bundled["path"],
            &bundled["dir"],
            &bundled["score"]
        ),
        (&json!("unknown"), &Value::Null, &Value::Null, &Value::Null)
    );
    assert_eq!(
        (
            &bundled["usage"]["calls"],
            &bundled["usage"]["lifetime_calls"],
            &bundled["usage"]["tokens"]
        ),
        (&json!(1), &json!(3), &json!(8))
    );

    assert_eq!(
        keys(skills, "agy"),
        [
            "agy:agy-off",
            "agy:agy-own",
            "agy:demo-shared",
            "agy:extra",
            "agy:idle:rest",
            "agy:kit:build",
            "agy:planner",
            "agy:shared-one"
        ]
    );
    assert_eq!(row(skills, "agy:agy-off")["enabled"], false);
    assert_eq!(
        (
            &row(skills, "agy:planner")["source"],
            &row(skills, "agy:extra")["source"]
        ),
        (&json!("builtin"), &json!("builtin"))
    );
    assert_eq!(
        (
            &row(skills, "agy:kit:build")["enabled"],
            &row(skills, "agy:idle:rest")["enabled"]
        ),
        (&json!(true), &json!(false))
    );
    let shared = row(skills, "agy:shared-one");
    assert_eq!(
        (&shared["source"], &shared["origin"], &shared["removable"]),
        (&json!("user"), &json!(".agents"), &json!(true))
    );
    assert_eq!(
        (&shared["usage"]["calls"], &shared["usage"]["tokens"]),
        (&json!(1), &json!(0))
    );

    assert_eq!(
        keys(skills, "codex"),
        [
            "codex:codex-off",
            "codex:codex-own",
            "codex:demo-shared",
            "codex:shared-one",
            "codex:sys-skill"
        ]
    );
    assert_eq!(row(skills, "codex:codex-off")["enabled"], false);
    let system = row(skills, "codex:sys-skill");
    assert_eq!(
        (&system["source"], &system["dir"], &system["removable"]),
        (
            &json!("builtin"),
            &json!("~/.codex/skills/.system"),
            &json!(false)
        )
    );
    let ours = row(skills, "codex:shared-one");
    assert_eq!(
        (&ours["path"], &ours["dir"]),
        (&shared["path"], &shared["dir"]),
        "one folder, same strings under every agent"
    );
    assert_eq!(ours["dir"], "~/.agents/skills");
    assert_eq!(ours["usage"]["calls"], 0);
    assert_eq!(row(skills, "codex:demo-shared")["usage"]["calls"], 1);
    assert_eq!(row(skills, "agy:demo-shared")["usage"]["calls"], 0);
    assert!(keys(skills, "grok").is_empty());

    let mcp = &o["mcp"];
    assert_eq!(
        keys(mcp, "claude"),
        [
            "claude:claude_ai_Linear",
            "claude:claude_ai_Notion",
            "claude:local-tools",
            "claude:plugin_design_figma",
            "claude:plugin_design_google_calendar",
            "claude:plugin_engineering_pager",
            "claude:plugin_off_idle",
            "claude:remote_api",
            "claude:web-db",
            "claude:web-docs"
        ]
    );
    let local = row(mcp, "claude:local-tools");
    assert_eq!(
        (
            &local["transport"],
            &local["target"],
            &local["scope"],
            &local["display"],
            &local["enabled"]
        ),
        (
            &json!("stdio"),
            &json!("server-bin"),
            &json!("user"),
            &Value::Null,
            &json!(true)
        )
    );
    assert_eq!(
        (&local["usage"]["calls"], &local["usage"]["tokens"]),
        (&json!(1), &json!(8))
    );
    assert_eq!(local["tools"], json!([{"name": "run", "calls": 1}]));
    let remote = row(mcp, "claude:remote_api");
    assert_eq!(
        (&remote["display"], &remote["transport"], &remote["target"]),
        (
            &json!("remote api"),
            &json!("http"),
            &json!("mcp.example.com")
        )
    );
    let db = row(mcp, "claude:web-db");
    assert_eq!(
        (&db["scope"], &db["origin"], &db["target"]),
        (&json!("project"), &json!("web"), &json!("npx"))
    );
    let docs = row(mcp, "claude:web-docs");
    assert_eq!(
        (&docs["scope"], &docs["origin"], &docs["target"]),
        (&json!("project"), &json!("web"), &json!("docs.example.org")),
        "the project's .mcp.json is read, and ~/.claude.json wins for a name in both"
    );
    let plugin = |key: &str| {
        let m = row(mcp, key);
        json!([
            m["display"],
            m["scope"],
            m["origin"],
            m["target"],
            m["enabled"],
            m["needs_login"]
        ])
    };
    assert_eq!(
        plugin("claude:plugin_design_figma"),
        json!([
            "figma",
            "plugin",
            "design",
            "mcp.figma.example",
            true,
            false
        ])
    );
    assert_eq!(
        plugin("claude:plugin_design_google_calendar"),
        json!([
            "google calendar",
            "plugin",
            "design",
            "cal.example.com",
            true,
            true
        ])
    );
    assert_eq!(
        plugin("claude:plugin_engineering_pager"),
        json!(["pager", "plugin", "engineering", "pager-mcp", true, false]),
        "the file named in plugin.json, of the generation in use"
    );
    assert_eq!(plugin("claude:plugin_off_idle")[4], false);
    assert_eq!(
        plugin("claude:claude_ai_Notion"),
        json!(["claude.ai Notion", "connector", null, null, true, true]),
        "a connector that was never used"
    );
    let linear = row(mcp, "claude:claude_ai_Linear");
    assert_eq!(
        (
            &linear["scope"],
            &linear["display"],
            &linear["transport"],
            &linear["target"]
        ),
        (
            &json!("connector"),
            &json!("claude.ai Linear"),
            &json!("unknown"),
            &Value::Null
        )
    );
    assert_eq!(
        (
            &linear["usage"]["calls"],
            &linear["usage"]["tokens"],
            &linear["usage"]["cache_read"],
            &linear["result_tokens"]
        ),
        (&json!(1), &json!(8), &json!(50), &json!(3))
    );
    assert_eq!(keys(mcp, "agy"), ["agy:cloud", "agy:files"]);
    let files = row(mcp, "agy:files");
    assert_eq!(
        (
            &files["transport"],
            &files["target"],
            &files["usage"]["calls"]
        ),
        (&json!("stdio"), &json!("node"), &json!(1)),
        "only transcript_full.jsonl is read when both exist"
    );
    let cloud = row(mcp, "agy:cloud");
    assert_eq!(
        (&cloud["transport"], &cloud["target"], &cloud["enabled"]),
        (&json!("http"), &json!("agy.example.net"), &json!(false))
    );
    assert_eq!(keys(mcp, "codex"), ["codex:demo", "codex:remote"]);
    let demo = row(mcp, "codex:demo");
    assert_eq!(
        (&demo["target"], &demo["usage"]["calls"], &demo["tools"]),
        (
            &json!("demo-server"),
            &json!(2),
            &json!([{"name": "echo", "calls": 2}])
        )
    );
    assert!(demo["result_tokens"].as_i64().unwrap() > 0);
    assert_eq!(
        (
            &row(mcp, "codex:remote")["enabled"],
            &row(mcp, "codex:remote")["target"]
        ),
        (&json!(false), &json!("codex.example.org"))
    );
    assert!(
        keys(mcp, "grok").is_empty(),
        "a folder with only config and hooks is not an install"
    );

    let again = rig.overview().await;
    assert_eq!(
        (&again["skills"], &again["mcp"]),
        (&o["skills"], &o["mcp"]),
        "a second scan adds nothing"
    );

    let detail = rig.ok("skill", json!({"key": "claude:notes"})).await;
    no_secrets("skill detail", &detail);
    assert_eq!(detail["skill"], *notes);
    assert_eq!(detail["checks"].as_array().unwrap().len(), 7);
    assert_eq!(
        detail["checks"][6],
        json!({"id": "links_resolve", "ok": true, "detail": null})
    );
    assert_eq!(
        detail["file_list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["SKILL.md", "references/keys.md", "scripts/run.sh"]
    );
    let text = detail["text"].as_str().unwrap();
    assert!(text.contains("Follow these steps") && text.contains("password: [REDACTED]"));
    let days = detail["days"].as_array().unwrap();
    assert_eq!(days.len(), 30);
    assert_eq!(
        days.iter()
            .map(|d| d["calls"].as_i64().unwrap())
            .sum::<i64>(),
        1
    );
    assert_eq!(
        days.iter()
            .map(|d| d["tokens"].as_i64().unwrap())
            .sum::<i64>(),
        150
    );
    assert_eq!(
        detail["tokens"],
        json!({"input": 100, "output": 20, "cache_write": 30, "cache_read": 4000})
    );
    assert_eq!(detail["review"], Value::Null);
    let unknown = rig
        .ok("skill", json!({"key": "claude:update-config"}))
        .await;
    assert_eq!(
        (
            &unknown["text"],
            unknown["checks"].as_array().unwrap().len(),
            unknown["file_list"].as_array().unwrap().len()
        ),
        (&Value::Null, 0, 0)
    );
    let server = rig
        .ok("mcp", json!({"key": "claude:claude_ai_Linear"}))
        .await;
    no_secrets("mcp detail", &server);
    assert_eq!(server["mcp"], *linear);
    assert_eq!(server["tools"][0]["name"], "list_issues");
    assert!(server["tools"][0]["last_used"].is_string());
    assert_eq!(
        server["days"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["calls"].as_i64().unwrap())
            .sum::<i64>(),
        1
    );
    assert_eq!(server["tokens"]["cache_read"], 50);
    for (method, key, code) in [
        ("skill", "claude:nope", "not_found"),
        ("skill", "nope", "invalid"),
        ("skill", "other:x", "invalid"),
        ("skill", "library:../x", "not_found"),
        ("skill", "dir:/etc/passwd", "not_found"),
        ("skill", "library:nope", "not_found"),
        ("mcp", "claude:nope", "not_found"),
        ("mcp", "x", "invalid"),
    ] {
        assert_eq!(
            rig.call(method, json!({"key": key}))
                .await
                .unwrap_err()
                .code(),
            code,
            "{method} {key}"
        );
    }

    for (method, args) in [
        ("save", json!({"key": "claude:notes"})),
        (
            "install",
            json!({"key": "library:notes", "provider": "codex"}),
        ),
        (
            "uninstall",
            json!({"key": "library:notes", "provider": "codex"}),
        ),
        ("delete", json!({"name": "notes"})),
        ("review", json!({"key": "claude:notes"})),
        ("reveal", json!({"key": "claude:notes"})),
    ] {
        let e = rig
            .rpc
            .call(&format!("skillhub.{method}"), args)
            .await
            .unwrap_err();
        assert_eq!(
            (e.code(), e.key()),
            ("forbidden", Some("server.error.screen_only")),
            "{method}"
        );
    }
    assert!(!rig.library().join("notes").exists());
    assert!(rig.opened.lock().unwrap().is_empty());

    let saved = rig.ok("save", json!({"key": "claude:notes"})).await;
    assert_eq!(
        (
            &saved["name"],
            &saved["description"],
            &saved["files"],
            &saved["score"]
        ),
        (&json!("notes"), &json!(WHEN), &json!(3), &json!(100))
    );
    assert_eq!(
        saved["origin"],
        json!({"provider": "claude", "id": "notes"})
    );
    assert_eq!(
        saved["installs"],
        json!({"claude": "installed", "agy": "absent", "codex": "absent", "grok": "unavailable", "gemini": "unavailable", "cursor": "unavailable"})
    );
    assert!(rig.library().join("notes/.tting-skill.json").is_file());
    assert!(!rig.library().join("notes/.DS_Store").exists());
    let o = rig.ok("overview", json!({})).await;
    assert_eq!(row(&o["skills"], "claude:notes")["saved"], "same");
    assert_eq!(o["library"], json!([saved]));
    let kept = rig.ok("skill", json!({"key": "library:notes"})).await;
    assert_eq!(
        (
            &kept["skill"]["key"],
            &kept["skill"]["provider"],
            &kept["skill"]["saved"]
        ),
        (&json!("library:notes"), &json!("claude"), &json!("same"))
    );
    assert!(
        kept["skill"]["dir"]
            .as_str()
            .unwrap()
            .ends_with("/skill-library")
    );
    assert_eq!(kept["checks"].as_array().unwrap().len(), 7);

    for key in ["claude:notes", "codex:shared-one", "library:notes"] {
        assert_eq!(rig.ok("reveal", json!({"key": key})).await, json!({}));
    }
    assert_eq!(
        *rig.opened.lock().unwrap(),
        [
            rig.home.claude().join("skills/notes"),
            rig.home.path().join(".agents/skills/shared-one"),
            rig.library().join("notes"),
        ]
    );
    for (key, code) in [
        ("claude:update-config", "not_found"),
        ("claude:../../etc", "not_found"),
        ("library:nope", "not_found"),
        ("library:../notes", "not_found"),
        ("dir:/etc", "not_found"),
        ("/etc", "invalid"),
    ] {
        let e = rig.call("reveal", json!({"key": key})).await.unwrap_err();
        assert_eq!(e.code(), code, "{key}");
    }
    assert_eq!(
        rig.opened.lock().unwrap().len(),
        3,
        "only folders from the inventory are opened"
    );
    for (key, code) in [
        ("claude:update-config", "not_found"),
        ("claude:nope", "not_found"),
        ("library:notes", "invalid"),
    ] {
        assert_eq!(
            rig.call("save", json!({"key": key}))
                .await
                .unwrap_err()
                .code(),
            code,
            "{key}"
        );
    }

    let placed = rig
        .ok(
            "install",
            json!({"key": "library:notes", "provider": "codex"}),
        )
        .await;
    assert_eq!(
        placed["installs"],
        json!({"claude": "installed", "agy": "installed", "codex": "installed", "grok": "unavailable", "gemini": "unavailable", "cursor": "unavailable"}),
        "the shared folder is read by Antigravity too"
    );
    let target = rig.home.path().join(".agents/skills/notes");
    assert!(target.join("scripts/run.sh").is_file() && !target.join(".tting-skill.json").exists());
    let o = rig.ok("overview", json!({})).await;
    assert_eq!(
        (
            &row(&o["skills"], "codex:notes")["saved"],
            &row(&o["skills"], "codex:notes")["origin"]
        ),
        (&json!("same"), &json!(".agents"))
    );
    assert_eq!(
        rig.call(
            "install",
            json!({"key": "library:notes", "provider": "grok"})
        )
        .await
        .unwrap_err()
        .code(),
        "unavailable"
    );
    assert_eq!(
        rig.call(
            "install",
            json!({"key": "library:nope", "provider": "codex"})
        )
        .await
        .unwrap_err()
        .code(),
        "not_found"
    );
    assert_eq!(
        rig.call(
            "install",
            json!({"key": "library:../x", "provider": "codex"})
        )
        .await
        .unwrap_err()
        .code(),
        "not_found"
    );
    assert_eq!(
        rig.call(
            "install",
            json!({"key": "library:notes", "provider": "other"})
        )
        .await
        .unwrap_err()
        .code(),
        "invalid"
    );

    let source = rig.home.claude().join("skills/notes/SKILL.md");
    let edited = std::fs::read_to_string(&source).unwrap() + "\nOne more rule.\n";
    std::fs::write(&source, edited).unwrap();
    let o = rig.ok("overview", json!({})).await;
    assert_eq!(row(&o["skills"], "claude:notes")["saved"], "differs");
    assert_eq!(o["library"][0]["installs"]["claude"], "differs");
    let e = rig
        .call("save", json!({"key": "claude:notes"}))
        .await
        .unwrap_err();
    assert_eq!(
        (e.code(), e.key(), e.vars()["name"].as_str()),
        (
            "conflict",
            Some("server.error.skillhub_exists"),
            Some("notes")
        )
    );
    let replaced = rig
        .ok("save", json!({"key": "claude:notes", "replace": true}))
        .await;
    assert_eq!(
        (
            &replaced["installs"]["claude"],
            &replaced["installs"]["codex"]
        ),
        (&json!("installed"), &json!("differs"))
    );
    assert_eq!(rig.removed("library"), 1);
    let e = rig
        .call(
            "install",
            json!({"key": "library:notes", "provider": "codex"}),
        )
        .await
        .unwrap_err();
    assert_eq!(
        (e.code(), e.key()),
        ("conflict", Some("server.error.skillhub_exists"))
    );
    let placed = rig
        .ok(
            "install",
            json!({"key": "library:notes", "provider": "codex", "replace": true}),
        )
        .await;
    assert_eq!(placed["installs"]["codex"], "installed");
    assert_eq!(rig.removed("codex"), 1);
    assert!(
        std::fs::read_to_string(target.join("SKILL.md"))
            .unwrap()
            .contains("One more rule.")
    );

    let gone = rig
        .ok(
            "uninstall",
            json!({"key": "library:notes", "provider": "codex"}),
        )
        .await;
    assert_eq!(
        (&gone["installs"]["codex"], &gone["installs"]["agy"]),
        (&json!("absent"), &json!("absent"))
    );
    assert!(!target.exists());
    assert_eq!(rig.removed("codex"), 2);
    assert_eq!(
        rig.call(
            "uninstall",
            json!({"key": "library:notes", "provider": "codex"})
        )
        .await
        .unwrap_err()
        .code(),
        "not_found"
    );
    assert_eq!(
        rig.call(
            "uninstall",
            json!({"key": "library:codex-own", "provider": "codex"})
        )
        .await
        .unwrap_err()
        .code(),
        "not_found"
    );
    assert!(
        rig.home
            .path()
            .join(".codex/skills/codex-own/SKILL.md")
            .is_file()
    );
    assert_eq!(
        rig.call(
            "uninstall",
            json!({"key": "library:notes", "provider": "grok"})
        )
        .await
        .unwrap_err()
        .code(),
        "unavailable"
    );

    let review = rig.ok("review", json!({"key": "claude:notes"})).await;
    assert_eq!(
        (&review["score"], &review["summary"], &review["current"]),
        (&json!(82), &json!("쓸 만하다"), &json!(true))
    );
    assert_eq!(
        (&review["strengths"], &review["improvements"]),
        (&json!(["언제 쓰는지 분명하다"]), &json!(["예시를 더한다"]))
    );
    assert!(review["model"].as_str().is_some_and(|m| !m.is_empty()) && review["at"].is_string());
    {
        let calls = rig.model.lock().unwrap();
        let (system, input, language) = &calls[0];
        assert!(system.starts_with("You review an agent skill"));
        assert!(input.contains("Folder name: notes") && input.contains("One more rule."));
        assert!(input.contains("[REDACTED]") && !input.contains("SECRET"));
        assert!(input.contains("references/keys.md (") && input.contains("scripts/run.sh ("));
        assert_eq!(language, "ko");
    }
    let detail = rig.ok("skill", json!({"key": "claude:notes"})).await;
    assert_eq!(detail["review"], review);
    std::fs::write(
        &source,
        std::fs::read_to_string(&source).unwrap() + "\nAnd another.\n",
    )
    .unwrap();
    let detail = rig.ok("skill", json!({"key": "claude:notes"})).await;
    assert_eq!(
        (&detail["review"]["current"], &detail["review"]["score"]),
        (&json!(false), &json!(82))
    );
    let kept = rig.ok("review", json!({"key": "library:notes"})).await;
    assert_eq!(kept["current"], true);
    assert_eq!(
        rig.ok("skill", json!({"key": "library:notes"})).await["review"],
        kept
    );
    assert_eq!(
        rig.call("review", json!({"key": "claude:update-config"}))
            .await
            .unwrap_err()
            .code(),
        "not_found"
    );
    assert_eq!(rig.model.lock().unwrap().len(), 2);

    assert_eq!(rig.ok("delete", json!({"name": "notes"})).await, json!({}));
    assert_eq!(rig.removed("library"), 2);
    assert_eq!(
        rig.call("delete", json!({"name": "notes"}))
            .await
            .unwrap_err()
            .code(),
        "not_found"
    );
    let o = rig.ok("overview", json!({})).await;
    assert_eq!(
        (&o["library"], &row(&o["skills"], "claude:notes")["saved"]),
        (&json!([]), &Value::Null)
    );
    assert!(rig.home.claude().join("skills/notes/SKILL.md").is_file());
}

#[tokio::test]
async fn grok_reads_its_own_shared_and_claude_folders() {
    let home = Home {
        dir: tempfile::tempdir().unwrap(),
    }
    .with_claude()
    .with_shared()
    .with_grok();
    write(&home.path().join(".codex/hooks.json"), "{}");
    let mut rig = Rig::new(home).await;
    let o = rig.overview().await;
    no_secrets("overview", &o);
    assert_eq!(
        o["providers"][2],
        json!({"id": "codex", "installed": false, "skills_dir": null, "usage": "logs", "token_usage": false})
    );
    assert_eq!(
        o["providers"][3],
        json!({"id": "grok", "installed": true, "skills_dir": "~/.grok/skills", "usage": "logs", "token_usage": false})
    );
    assert!(keys(&o["skills"], "codex").is_empty() && keys(&o["skills"], "agy").is_empty());

    let skills = &o["skills"];
    assert_eq!(
        keys(skills, "grok"),
        [
            "grok:demo-grok",
            "grok:demo-shared",
            "grok:notes",
            "grok:shared-one"
        ]
    );
    let own = row(skills, "grok:demo-grok");
    assert_eq!(
        (&own["origin"], &own["removable"], &own["usage"]["calls"]),
        (&Value::Null, &json!(true), &json!(1))
    );
    assert!(
        own["usage"]["last_used"].is_string(),
        "a use without a time takes the file's"
    );
    assert_eq!(
        (
            &row(skills, "grok:shared-one")["enabled"],
            &row(skills, "grok:shared-one")["origin"]
        ),
        (&json!(false), &json!(".agents"))
    );
    let compat = row(skills, "grok:notes");
    let claude = row(skills, "claude:notes");
    assert_eq!(
        (&compat["source"], &compat["origin"], &compat["removable"]),
        (&json!("user"), &json!(".claude"), &json!(false))
    );
    assert_eq!(
        (&compat["path"], &compat["dir"]),
        (&claude["path"], &claude["dir"])
    );
    let demo = row(&o["mcp"], "grok:demo");
    assert_eq!(
        (&demo["target"], &demo["usage"]["calls"], &demo["tools"]),
        (
            &json!("demo-server"),
            &json!(1),
            &json!([{"name": "echo", "calls": 1}])
        )
    );
    assert_eq!(
        keys(&o["mcp"], "grok"),
        ["grok:demo"],
        "Claude's servers are not listed again"
    );
    assert_eq!(o["scan"]["files"], 4);

    // Claude 폴더의 스킬은 Grok 의 넣기 · 빼기 대상이 아니다.
    let saved = rig.ok("save", json!({"key": "grok:notes"})).await;
    assert_eq!(
        (
            &saved["installs"]["grok"],
            &saved["installs"]["claude"],
            &saved["origin"]["provider"]
        ),
        (&json!("absent"), &json!("installed"), &json!("grok"))
    );
    assert_eq!(
        rig.call(
            "uninstall",
            json!({"key": "library:notes", "provider": "grok"})
        )
        .await
        .unwrap_err()
        .code(),
        "not_found"
    );
    let placed = rig
        .ok(
            "install",
            json!({"key": "library:notes", "provider": "grok"}),
        )
        .await;
    assert_eq!(placed["installs"]["grok"], "installed");
    assert!(
        rig.home
            .path()
            .join(".grok/skills/notes/SKILL.md")
            .is_file()
    );
    let o = rig.ok("overview", json!({})).await;
    let mine = row(&o["skills"], "grok:notes");
    assert_eq!(
        (&mine["origin"], &mine["removable"], &mine["dir"]),
        (&Value::Null, &json!(true), &json!("~/.grok/skills"))
    );

    let config = rig.home.path().join(".grok/config.toml");
    let off = std::fs::read_to_string(&config).unwrap() + "\n[compat.claude]\nskills = false\n";
    std::fs::write(&config, off).unwrap();
    rig.ok(
        "uninstall",
        json!({"key": "library:notes", "provider": "grok"}),
    )
    .await;
    let o = rig.ok("overview", json!({})).await;
    assert_eq!(
        keys(&o["skills"], "grok"),
        ["grok:demo-grok", "grok:demo-shared", "grok:shared-one"]
    );
}

fn today() -> String {
    local(Utc::now()).format("%Y-%m-%d").to_string()
}

#[tokio::test]
async fn usage_is_kept_one_by_one_and_filtered() {
    let home = Home {
        dir: tempfile::tempdir().unwrap(),
    }
    .with_claude()
    .with_shared()
    .with_antigravity();
    let chats = home.path().join(".gemini/tmp/web/chats");
    write(
        &chats.join("session-1.jsonl"),
        include_str!("fixtures/gemini-session.jsonl"),
    );
    let mut rig = Rig::new(home).await;
    rig.overview().await;

    // 2026-12-17 은 Gemini 표본의 날이라 시험을 돌리는 날에 따라 범위 밖일 수 있다.
    let mine = json!({"days": 7, "agent": "claude"});
    let grid = rig.ok("usage", mine).await;
    no_secrets("usage", &grid);
    assert_eq!(grid["days"].as_array().unwrap().len(), 7);
    assert_eq!(
        (&grid["calls"], &grid["skills"], &grid["mcp"]),
        (&json!(5), &json!(3), &json!(2))
    );
    let sum = |v: &Value| -> i64 { v.as_array().unwrap().iter().filter_map(Value::as_i64).sum() };
    for d in grid["days"].as_array().unwrap() {
        assert_eq!(d["hours"].as_array().unwrap().len(), 24);
        assert_eq!(sum(&d["hours"]), d["calls"].as_i64().unwrap());
    }
    let agents: Vec<&str> = grid["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["agent"].as_str().unwrap())
        .collect();
    assert!(agents.contains(&"claude") && agents.contains(&"agy"));
    assert!(grid["first_day"].is_string());

    let at = local(Utc::now() - Duration::minutes(60));
    let day = at.format("%Y-%m-%d").to_string();
    let page = rig
        .ok(
            "events",
            json!({"day": day, "agent": "claude", "kind": "mcp"}),
        )
        .await;
    no_secrets("events", &page);
    assert_eq!(page["more"], false);
    let items = page["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let linear = items.iter().find(|i| i["tool"] == "list_issues").unwrap();
    assert_eq!(
        (&linear["name"], &linear["key"], &linear["kind"]),
        (
            &json!("claude.ai Linear"),
            &json!("claude:claude_ai_Linear"),
            &json!("mcp")
        )
    );
    let hour = at.format("%H").to_string().parse::<u32>().unwrap();
    let here = json!({"day": day, "hour": hour, "agent": "claude", "limit": 2});
    let page = rig.ok("events", here).await;
    assert_eq!(
        (page["items"].as_array().unwrap().len(), &page["more"]),
        (2, &json!(true))
    );
    let other = json!({"day": day, "hour": (hour + 12) % 24, "agent": "claude"});
    assert_eq!(rig.ok("events", other).await["items"], json!([]));
    let found = json!({"day": day, "q": "AI LINEAR"});
    assert_eq!(
        rig.ok("events", found).await["items"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "the shown name is searched too"
    );
    let one = json!({"days": 7, "keys": ["claude:notes", "claude:local-tools"]});
    assert_eq!(rig.ok("usage", one).await["calls"], 2);
    let none = json!({"days": 7, "keys": ["claude:deploy"]});
    assert_eq!(rig.ok("usage", none).await["calls"], 0);
    let bad = json!({"day": day, "hour": 24});
    assert_eq!(rig.call("events", bad).await.unwrap_err().code(), "invalid");

    let o = rig.overview().await;
    let probe = row(&o["mcp"], "gemini:my_probe_two");
    assert_eq!(
        (&probe["display"], &probe["usage"]["calls"]),
        (&json!("my_probe two"), &json!(2))
    );
    assert_eq!(row(&o["skills"], "gemini:demo-notes")["usage"]["calls"], 1);
}

mod setup {
    use super::*;

    /// 진짜 CLI 처럼 홈의 설정 파일을 고치는 가짜. 부른 인자를 `calls.log` 에 남긴다.
    fn fake_cli(home: &Path, name: &str, body: &str) {
        let path = home.join(".local/bin").join(name);
        write(
            &path,
            &format!("#!/bin/sh\necho \"{name} $*\" >> \"$HOME/calls.log\"\n{body}\n"),
        );
        tting_task_manager_platform::set_executable(&path).unwrap();
    }

    fn agent<'a>(v: &'a Value, id: &str) -> &'a Value {
        v["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["agent"] == id)
            .unwrap()
    }

    fn read(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[tokio::test]
    async fn puts_the_mcp_and_the_skill_into_each_agent() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let home = Home {
            dir: tempfile::tempdir().unwrap(),
        }
        .with_claude()
        .with_codex();
        let at = home.path().to_path_buf();
        fake_cli(
            &at,
            "codex",
            r#"if [ "$2" = add ]; then printf '[mcp_servers.%s]\nurl = "%s"\n' "$3" "$5" > "$HOME/.codex/config.toml"; else : > "$HOME/.codex/config.toml"; fi"#,
        );
        fake_cli(
            &at,
            "claude",
            "echo 'Error: password: SECRET-CLI' >&2; exit 1",
        );
        let rig = Rig::new(home).await;

        let s = rig.ok("setup", json!({})).await;
        assert_eq!(
            (&s["mcp_name"], &s["skill_name"]),
            (
                &json!("tting-task-manager-connect"),
                &json!("tting-task-manager")
            )
        );
        assert!(s["mcp_url"].as_str().unwrap().ends_with("/mcp/connect"));
        assert_eq!(
            *agent(&s, "codex"),
            json!({"agent": "codex", "installed": true, "usage": "logs", "needs_hook": false, "mcp": "absent", "skill": "absent"})
        );
        assert_eq!(
            *agent(&s, "cursor"),
            json!({"agent": "cursor", "installed": false, "usage": "none", "needs_hook": true, "mcp": "unavailable", "skill": "unavailable"})
        );

        let set =
            |agent: &str, part: &str, on: bool| json!({"agent": agent, "part": part, "on": on});
        let s = rig.ok("setup_set", set("codex", "mcp", true)).await;
        assert_eq!(agent(&s, "codex")["mcp"], "installed");
        rig.ok("setup_set", set("codex", "mcp", true)).await;
        let s = rig.ok("setup_set", set("codex", "mcp", false)).await;
        assert_eq!(agent(&s, "codex")["mcp"], "absent");
        let calls = std::fs::read_to_string(at.join("calls.log")).unwrap();
        let calls: Vec<&str> = calls.lines().collect();
        assert_eq!(calls.len(), 2, "already on is left alone: {calls:?}");
        assert!(
            calls[0]
                .starts_with("codex mcp add tting-task-manager-connect --url http://127.0.0.1:")
        );
        assert_eq!(calls[1], "codex mcp remove tting-task-manager-connect");

        let e = rig
            .call("setup_set", set("claude", "mcp", true))
            .await
            .unwrap_err();
        assert_eq!(e.key(), Some("server.error.skillhub_setup_failed"));
        assert!(!e.vars()["reason"].as_str().unwrap().contains("SECRET"));

        let s = rig.ok("setup_set", set("claude", "skill", true)).await;
        assert_eq!(agent(&s, "claude")["skill"], "installed");
        let file = at.join(".claude/skills/tting-task-manager/SKILL.md");
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("get_usage")
        );
        std::fs::write(&file, "---\nname: tting-task-manager\n---\nold").unwrap();
        let s = rig.ok("setup", json!({})).await;
        assert_eq!(agent(&s, "claude")["skill"], "differs");
        let s = rig.ok("setup_set", set("claude", "skill", true)).await;
        assert_eq!(agent(&s, "claude")["skill"], "installed");
        assert_eq!(rig.removed("claude"), 1, "the old copy is kept aside");
        let s = rig.ok("setup_set", set("codex", "skill", true)).await;
        assert!(
            at.join(".codex/skills/tting-task-manager/SKILL.md")
                .is_file()
        );
        assert!(!at.join(".agents/skills/tting-task-manager").exists());
        let on = |id: &str| agent(&s, id)["skill"].clone();
        assert_eq!(
            (on("claude"), on("codex")),
            (json!("installed"), json!("installed"))
        );
        for _ in 0..2 {
            let s = rig.ok("setup_set", set("claude", "skill", false)).await;
            assert_eq!(agent(&s, "claude")["skill"], "absent");
            assert_eq!(agent(&s, "codex")["skill"], "installed");
        }

        for (args, code) in [
            (set("codex", "hook", true), "invalid"),
            (set("cursor", "skill", true), "unavailable"),
        ] {
            assert_eq!(rig.call("setup_set", args).await.unwrap_err().code(), code);
        }
        let from_outside = rig
            .rpc
            .call("skillhub.setup_set", set("codex", "mcp", true))
            .await;
        assert_eq!(from_outside.unwrap_err().code(), "forbidden");
    }

    /// 앱 이름이 바뀌기 전에 넣어 둔 전용 MCP · 스킬은 앱이 켜질 때 새 이름으로 바뀐다. 남이 넣은 것은 그대로다.
    #[tokio::test]
    async fn setup_under_the_old_app_name_moves_to_the_new_name() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let old = tting_task_manager_base::legacy::NAME;
        let old_mcp = format!("{old}-connect");
        let home = Home {
            dir: tempfile::tempdir().unwrap(),
        }
        .with_claude()
        .with_codex();
        let at = home.path().to_path_buf();
        let codex = at.join(".codex/config.toml");
        write(
            &codex,
            &format!(
                "[mcp_servers]\nlinear = {{ url = \"https://mcp.linear.example\" }}\n{old_mcp} = {{ url = \"http://127.0.0.1:7990/mcp/connect\" }}\n"
            ),
        );
        fake_cli(
            &at,
            "codex",
            r#"f="$HOME/.codex/config.toml"
if [ "$2" = add ]; then echo "$3 = { url = \"$5\" }" >> "$f"; else grep -v "^$3 = " "$f" > "$f.tmp"; mv "$f.tmp" "$f"; fi"#,
        );
        skill(&at.join(".claude/skills"), old, WHEN);
        std::fs::create_dir_all(at.join(".cursor/extensions")).unwrap();
        let cursor = at.join(".cursor/mcp.json");
        write(
            &cursor,
            &json!({"mcpServers": {"z": {"url": "https://z.example.com"}, &old_mcp: {"url": "http://127.0.0.1:7990/mcp/connect"}}})
                .to_string(),
        );
        write(&at.join("app/tting-task-manager"), "");

        let rig = Rig::new(home).await;
        tting_task_manager_skillhub::spawn_loops(rig.t.ctx.clone());
        let skills = at.join(".claude/skills");
        for _ in 0..100 {
            let done = !skills.join(old).exists()
                && !std::fs::read_to_string(&codex).unwrap().contains(&old_mcp)
                && !std::fs::read_to_string(&cursor).unwrap().contains(&old_mcp);
            if done {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }

        assert!(!skills.join(old).exists());
        assert!(
            std::fs::read_to_string(skills.join("tting-task-manager/SKILL.md"))
                .unwrap()
                .contains("get_usage")
        );
        assert_eq!(rig.removed("claude"), 1, "the old copy is kept aside");
        assert!(skills.join("notes/SKILL.md").is_file());

        let text = std::fs::read_to_string(&codex).unwrap();
        assert!(
            text.contains("tting-task-manager-connect = { url = \"http://127.0.0.1:"),
            "{text}"
        );
        assert!(
            text.contains("linear = ") && !text.contains(&old_mcp),
            "{text}"
        );
        let calls = std::fs::read_to_string(at.join("calls.log")).unwrap();
        let calls: Vec<&str> = calls.lines().collect();
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert!(
            calls[0]
                .starts_with("codex mcp add tting-task-manager-connect --url http://127.0.0.1:")
        );
        assert_eq!(calls[1], format!("codex mcp remove {old_mcp}"));

        let servers = read(&cursor)["mcpServers"].clone();
        let names: Vec<&String> = servers.as_object().unwrap().keys().collect();
        assert_eq!(names, ["z", "tting-task-manager-connect"]);
        assert!(
            servers["tting-task-manager-connect"]["url"]
                .as_str()
                .unwrap()
                .ends_with("/mcp/connect")
        );

        let s = rig.ok("setup", json!({})).await;
        for id in ["codex", "cursor"] {
            assert_eq!(agent(&s, id)["mcp"], "installed", "{id}");
        }
        assert_eq!(agent(&s, "claude")["skill"], "installed");
        assert_eq!(
            agent(&s, "claude")["mcp"],
            "unavailable",
            "nothing was registered there"
        );
    }

    #[tokio::test]
    async fn cursor_gets_its_hook_by_itself_and_keeps_other_hooks() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let home = Home {
            dir: tempfile::tempdir().unwrap(),
        };
        let at = home.path().to_path_buf();
        let hooks = at.join(".cursor/hooks.json");
        let theirs = json!({"command": "/opt/other.sh"});
        write(
            &hooks,
            &json!({"version": 1, "hooks": {"stop": [theirs], "postToolUse": [theirs]}})
                .to_string(),
        );
        write(
            &at.join(".cursor/mcp.json"),
            r#"{"mcpServers": {"z": {"url": "https://z.example.com"}, "a": {"command": "a"}}}"#,
        );
        write(&at.join("app/tting-task-manager"), "");
        let before = std::fs::read_to_string(&hooks).unwrap();
        let at_home = |dir: &Path| Outside {
            homes: Homes::at(dir),
            model: Arc::new(FakeModel::default()),
            reveal: Arc::new(|_: &Path| Ok(())),
            cli: dir.join("app/tting-task-manager"),
        };
        let without = TestCtx::sqlite("language: ko\n").await;
        hub_with(&without.ctx, at_home(&at));
        tting_task_manager_skillhub::spawn_loops(without.ctx.clone());
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert_eq!(
            std::fs::read_to_string(&hooks).unwrap(),
            before,
            "only other apps' settings are there, Cursor itself is not"
        );

        std::fs::create_dir_all(at.join(".cursor/extensions")).unwrap();
        let mut rig = Rig::new(home).await;
        tting_task_manager_skillhub::spawn_loops(rig.t.ctx.clone());
        changed(&mut rig.events).await;
        let set = |part: &str, on: bool| json!({"agent": "cursor", "part": part, "on": on});
        let s = rig.ok("setup", json!({})).await;
        assert_eq!(agent(&s, "cursor")["usage"], "hook", "without being asked");
        let v = read(&hooks);
        assert_eq!(v["hooks"]["stop"], json!([theirs]));
        assert_eq!(v["hooks"]["postToolUse"][0], theirs);
        let ours = &v["hooks"]["postToolUse"][1];
        assert_eq!(ours["matcher"], "^Read$");
        let command = ours["command"].as_str().unwrap();
        assert!(command.ends_with("/app/tting-task-manager' usage-hook cursor"));
        assert_eq!(v["hooks"]["afterMCPExecution"].as_array().unwrap().len(), 1);

        let s = rig.ok("setup_set", set("hook", false)).await;
        assert_eq!(agent(&s, "cursor")["usage"], "none");
        assert_eq!(
            read(&hooks),
            serde_json::from_str::<Value>(&before).unwrap()
        );

        rig.ok("setup_set", set("mcp", true)).await;
        let servers = read(&at.join(".cursor/mcp.json"))["mcpServers"].clone();
        let names: Vec<&String> = servers.as_object().unwrap().keys().collect();
        assert_eq!(names, ["z", "a", "tting-task-manager-connect"]);
        let s = rig.ok("setup_set", set("mcp", false)).await;
        assert_eq!(agent(&s, "cursor")["mcp"], "absent");

        std::fs::write(&hooks, "{ // mine\n").unwrap();
        let e = rig.call("setup_set", set("hook", true)).await.unwrap_err();
        assert_eq!(e.key(), Some("server.error.skillhub_setup_failed"));
        assert_eq!(std::fs::read_to_string(&hooks).unwrap(), "{ // mine\n");
    }
}

#[tokio::test]
async fn other_agents_record_and_see_usage_through_the_mcp() {
    let home = Home {
        dir: tempfile::tempdir().unwrap(),
    }
    .with_claude();
    let mut rig = Rig::new(home).await;
    rig.overview().await;
    let ctx = rig.t.ctx.clone();
    let mut reg = ToolRegistry::new(
        tting_task_manager_skillhub::MCP_NAME,
        &["app-sessions/usage-mcp-tools"],
    )
    .on_call(tting_task_manager_skillhub::on_call(ctx.clone()));
    tting_task_manager_skillhub::tools(ctx.clone(), &mut reg).unwrap();
    tting_task_manager_skillhub::record_tool(ctx, &mut reg).unwrap();
    let from = |client: &str| ToolCtx {
        headers: [("mcp-session-id".to_string(), format!("{client}.01X"))].into(),
        ..ToolCtx::default()
    };
    let call = |name: &str, args: Value| json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}});

    let used = json!({"kind": "mcp", "name": "github", "tool": "search_code", "agent": "claude"});
    let r = reg
        .handle(call("record_usage", used.clone()), from("goose"))
        .await
        .unwrap();
    assert!(r["result"].get("isError").is_none(), "{r}");
    reg.handle(call("record_usage", used.clone()), from("claude-code"))
        .await
        .unwrap();
    let bad = json!({"kind": "mcp", "name": "a\nb"});
    let r = reg
        .handle(call("record_usage", bad), from("goose"))
        .await
        .unwrap();
    assert_eq!(r["result"]["isError"], true);

    while rig.events.try_recv().is_ok() {}
    let r = reg
        .handle(call("get_usage", json!({"days": 1})), from("goose"))
        .await
        .unwrap();
    assert!(r["result"].get("isError").is_none(), "{r}");
    changed(&mut rig.events).await;
    let day = today();
    let page = rig
        .ok("events", json!({"day": day, "agent": "goose"}))
        .await;
    let seen: Vec<(&str, &str)> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["name"].as_str().unwrap(), i["tool"].as_str().unwrap()))
        .collect();
    assert_eq!(
        seen,
        [
            ("tting-task-manager-connect", "get_usage"),
            ("github", "search_code")
        ],
        "what the app reads by itself is not recorded twice"
    );
    assert_eq!(page["items"][0]["key"], Value::Null);

    let args = json!({"agent": "goose", "q": "GITHUB"});
    let out = reg
        .call("list_usage", args, ToolCtx::default())
        .await
        .unwrap();
    assert_eq!(out.result["items"].as_array().unwrap().len(), 1);
    let out = reg
        .call("get_usage", json!({"agent": "goose"}), ToolCtx::default())
        .await
        .unwrap();
    assert_eq!(out.summary, "2 uses · 0 skills · 2 MCP");
    assert_eq!(out.result["names"][0]["agents"], json!(["goose"]));
    assert_eq!(out.result["days"].as_array().unwrap().len(), 1);
    let o = rig.ok("overview", json!({})).await;
    assert!(
        o["mcp"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["name"] != "github"),
        "the lists only show agents the app knows"
    );
}

async fn changed(events: &mut Receiver<ServerEvent>) {
    loop {
        let ev = events.recv().await.unwrap();
        if ev.kind == "changed" && ev.data["scope"] == "skillhub" {
            return;
        }
    }
}

#[tokio::test]
async fn a_review_outlives_its_caller_and_runs_once_per_skill() {
    let home = Home {
        dir: tempfile::tempdir().unwrap(),
    }
    .with_claude();
    let gate = Gate::default();
    let model = FakeModel {
        gate: Some(gate.clone()),
        ..FakeModel::default()
    };
    let mut rig = Rig::with_model(home, model).await;
    rig.overview().await;
    let key = json!({"key": "claude:notes"});

    {
        let leaving = rig.call("review", key.clone());
        tokio::pin!(leaving);
        tokio::select! {
            _ = &mut leaving => panic!("the model has not answered yet"),
            _ = gate.entered.notified() => {}
        }
    }
    let before = rig.ok("skill", key.clone()).await;
    assert_eq!(before["review"], Value::Null);
    while rig.events.try_recv().is_ok() {}
    gate.release.notify_one();
    changed(&mut rig.events).await;
    let stored = rig.ok("skill", key.clone()).await;
    assert_eq!(
        (&stored["review"]["score"], &stored["review"]["current"]),
        (&json!(82), &json!(true)),
        "the caller left, the review was still stored"
    );
    assert_eq!(rig.model.lock().unwrap().len(), 1);

    let (first, second, ()) = tokio::join!(
        rig.call("review", key.clone()),
        rig.call("review", key.clone()),
        async {
            gate.entered.notified().await;
            gate.release.notify_one();
        }
    );
    assert_eq!(first.unwrap(), second.unwrap());
    assert_eq!(
        rig.model.lock().unwrap().len(),
        2,
        "two callers at once share one model call"
    );

    let (missing, also_missing) = tokio::join!(
        rig.call("review", json!({"key": "claude:nope"})),
        rig.call("review", json!({"key": "claude:nope"})),
    );
    for e in [missing.unwrap_err(), also_missing.unwrap_err()] {
        assert_eq!(e.code(), "not_found");
    }
    gate.release.notify_one();
    let again = rig.ok("review", key).await;
    assert_eq!(again["score"], 82);
    assert_eq!(
        rig.model.lock().unwrap().len(),
        3,
        "a finished review can be run again"
    );
}

#[tokio::test]
async fn folders_the_user_picked_are_listed_and_go_into_agents() {
    let home = Home {
        dir: tempfile::tempdir().unwrap(),
    };
    let rig = Rig::new(home.with_claude()).await;
    let work = rig.home.path().join("work");
    skill(&work.join("app/.claude/skills"), "deploy", WHEN);
    skill(&work.join("more"), "review", WHEN);
    let dirs = ["app", "more", "gone"].map(|d| work.join(d).display().to_string());
    let config = format!(
        "skills: {}
",
        json!({ "dirs": dirs })
    );
    std::fs::write(rig.t.paths().config_file(), config).unwrap();
    rig.t.ctx.reload_config().unwrap();

    let o = rig.ok("overview", json!({})).await;
    let shown: Vec<_> = o["dirs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["shown"].as_str().unwrap(), d["found"] == true))
        .collect();
    assert_eq!(
        shown,
        [
            ("~/work/app", true),
            ("~/work/more", true),
            ("~/work/gone", false)
        ]
    );
    let deploy = &o["dirs"][0]["skills"][0];
    let source = work
        .join("app")
        .join(".claude")
        .join("skills")
        .join("deploy");
    let key = format!("dir:{}", source.display());
    assert_eq!(
        (&deploy["key"], &deploy["name"]),
        (&json!(key), &json!("deploy"))
    );
    assert_eq!(deploy["installs"]["claude"], "absent");
    let detail = rig.ok("skill", json!({"key": key})).await;
    assert_eq!(detail["skill"]["name"], "deploy");

    let args = json!({"key": key, "provider": "claude"});
    let placed = rig.ok("install", args.clone()).await;
    assert_eq!(placed["installs"]["claude"], "installed");
    let target = rig.home.path().join(".claude/skills/deploy");
    assert!(target.join("SKILL.md").is_file());
    let taken = rig.ok("uninstall", args).await;
    assert_eq!(taken["installs"]["claude"], "absent");
    assert!(!target.exists() && source.join("SKILL.md").is_file());
}

mod mcp_auth {
    use super::*;

    /// 진짜 `claude` 처럼 붙어 본 결과를 찍고, 로그인은 터미널이 아니면 거절한다. `approve-<서버>` 파일이 브라우저의 승인이다.
    const FAKE_CLAUDE: &str = r##"#!/bin/sh
logged() { grep -qxF "$1" "$HOME/logged-in" 2>/dev/null; }
line() { if logged "$1"; then echo "$1: $2 - ✔ Connected"; else echo "$1: $2 - ! Needs authentication"; fi; }
case "$1 $2" in
"mcp list")
  echo "Checking MCP server health…"
  echo
  line "claude.ai Notion" "https://mcp.notion.com/mcp"
  line "claude.ai Supabase" "https://mcp.supabase.com/mcp"
  echo "plugin:design:figma: https://mcp.figma.example/SECRET-PLUGIN-PATH (HTTP) - ✔ Connected"
  line "plugin:design:google calendar" "https://cal.example.com/mcp (HTTP)"
  echo "local-tools: /opt/tools/bin/server-bin --api-key SECRET-ARG - ✘ Failed to connect — spawn server-bin ENOENT password=SECRET-ISSUE"
  ;;
"mcp get")
  echo "$3:"
  if [ "$3" = web-docs ] || [ "$3" = web-db ]; then
    if [ ! -f "$PWD/.mcp.json" ]; then echo "No MCP server named \"$3\""; exit 1; fi
    if [ "$3" = web-db ] || logged "$3"; then echo "  Status: ✔ Connected"; else echo "  Status: ! Needs authentication"; echo "  URL: https://docs.example.org/mcp"; fi
  elif [ "$3" = local-tools ]; then
    if [ -f "$HOME/fixed" ]; then echo "  Status: ✔ Connected"; else echo "  Status: ✘ Failed to connect"; echo "  Issue: spawn server-bin ENOENT"; fi
  elif logged "$3"; then echo "  Status: ✔ Connected"
  else echo "  Status: ! Needs authentication"; fi
  ;;
"mcp login")
  [ -t 0 ] || { echo "Couldn't complete authentication for \"$3\": this isn't an interactive terminal."; exit 1; }
  if [ "$3" = web-docs ] && [ ! -f "$PWD/.mcp.json" ]; then echo "No MCP server named \"$3\""; exit 1; fi
  echo "Starting authentication for \"$3\"…"
  echo "If the browser didn't open, visit:"
  printf '  \033]8;;https://auth.example.com/authorize?state=abc\007https://auth.example.com/authorize?state=abc\033]8;;\007\n'
  while [ ! -f "$HOME/approve-$3" ]; do sleep 0.1; done
  echo "$3" >> "$HOME/logged-in"
  echo "Authenticated with \"$3\"."
  ;;
esac
"##;

    const URL: &str = "https://auth.example.com/authorize?state=abc";

    async fn until(rig: &Rig, what: &str, ok: impl Fn(&Value) -> bool) -> Value {
        let wait = async {
            loop {
                let o = rig.ok("overview", json!({})).await;
                if ok(&o) {
                    return o;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(30), wait)
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
    }

    fn mcp<'a>(o: &'a Value, key: &str) -> &'a Value {
        row(&o["mcp"], key)
    }

    #[tokio::test]
    async fn checks_signs_in_and_reconnects_through_the_cli() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let home = Home {
            dir: tempfile::tempdir().unwrap(),
        }
        .with_claude();
        let at = home.path().to_path_buf();
        let bin = at.join(".local/bin/claude");
        write(&bin, FAKE_CLAUDE);
        tting_task_manager_platform::set_executable(&bin).unwrap();
        let rig = Rig::new(home).await;

        let o = rig.ok("overview", json!({})).await;
        assert_eq!(
            o["mcp_checks"],
            json!([{"provider": "claude", "running": false, "checked_at": null, "error": null}]),
            "only a CLI with a command to check is listed"
        );
        let notion = mcp(&o, "claude:claude_ai_Notion");
        assert_eq!(
            (
                &notion["needs_login"],
                &notion["status"],
                &notion["can_login"]
            ),
            (&json!(true), &Value::Null, &json!(true)),
            "before a check the sign-in list of the CLI is used"
        );
        assert_eq!(
            mcp(&o, "claude:local-tools")["can_login"],
            false,
            "a stdio server has no sign-in"
        );

        let started = rig
            .ok("mcp_check", json!({"provider": "claude", "force": false}))
            .await;
        assert_eq!(started["running"], true);
        let o = until(&rig, "the check", |o| {
            o["mcp_checks"][0]["running"] == false
        })
        .await;
        no_secrets("checked servers", &o["mcp"]);
        assert!(o["mcp_checks"][0]["checked_at"].is_string());
        let supabase = mcp(&o, "claude:claude_ai_Supabase");
        assert_eq!(
            json!([
                supabase["display"],
                supabase["scope"],
                supabase["target"],
                supabase["status"],
                supabase["can_login"]
            ]),
            json!([
                "claude.ai Supabase",
                "connector",
                "mcp.supabase.com",
                "needs_login",
                true
            ]),
            "a connector only the CLI knows is listed"
        );
        assert_eq!(mcp(&o, "claude:plugin_design_figma")["status"], "connected");
        let remote = mcp(&o, "claude:remote_api");
        assert_eq!(
            json!([remote["status"], remote["needs_login"], remote["can_login"]]),
            json!(["unused", false, false]),
            "a server the CLI does not load has nothing to sign in to"
        );
        let docs = mcp(&o, "claude:web-docs");
        assert_eq!(
            json!([
                docs["status"],
                docs["can_login"],
                mcp(&o, "claude:web-db")["status"]
            ]),
            json!(["needs_login", true, "connected"]),
            "a project folder's server is checked in its folder"
        );
        assert_eq!(
            mcp(&o, "claude:claude_ai_Notion")["target"],
            "mcp.notion.com"
        );
        let local = mcp(&o, "claude:local-tools");
        assert_eq!(local["status"], "failed");
        assert!(
            local["issue"]
                .as_str()
                .unwrap()
                .starts_with("spawn server-bin ENOENT"),
            "{local}"
        );
        let again = rig
            .ok("mcp_check", json!({"provider": "claude", "force": false}))
            .await;
        assert_eq!(again["running"], false, "a fresh check is not repeated");

        let calendar = "claude:plugin_design_google_calendar";
        assert_eq!(
            rig.call("mcp_login", json!({"key": "claude:local-tools"}))
                .await
                .unwrap_err()
                .code(),
            "invalid"
        );
        rig.ok("mcp_login", json!({"key": calendar})).await;
        let o = until(&rig, "the sign-in address", |o| {
            mcp(o, calendar)["login"]["url"] == URL
        })
        .await;
        assert_eq!(mcp(&o, calendar)["status"], "needs_login");
        write(&at.join("approve-plugin:design:google calendar"), "");
        let o = until(&rig, "the sign-in", |o| mcp(o, calendar)["login"].is_null()).await;
        let signed = mcp(&o, calendar);
        assert_eq!(
            (&signed["status"], &signed["needs_login"]),
            (&json!("connected"), &json!(false))
        );

        let docs = "claude:web-docs";
        rig.ok("mcp_login", json!({"key": docs})).await;
        until(&rig, "the project sign-in address", |o| {
            mcp(o, docs)["login"]["url"] == URL
        })
        .await;
        write(&at.join("approve-web-docs"), "");
        let o = until(&rig, "the project sign-in", |o| {
            mcp(o, docs)["login"].is_null()
        })
        .await;
        assert_eq!(
            mcp(&o, docs)["status"],
            "connected",
            "a project server signs in from its folder"
        );

        let notion = "claude:claude_ai_Notion";
        rig.ok("mcp_login", json!({"key": notion})).await;
        until(&rig, "the second sign-in", |o| {
            mcp(o, notion)["login"]["url"] == URL
        })
        .await;
        rig.ok("mcp_login_cancel", json!({"key": notion})).await;
        let o = rig.ok("overview", json!({})).await;
        assert!(mcp(&o, notion)["login"].is_null());
        write(&at.join("approve-claude.ai Notion"), "");
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let logged = std::fs::read_to_string(at.join("logged-in")).unwrap();
        assert!(
            !logged.contains("Notion"),
            "a cancelled sign-in is stopped: {logged}"
        );

        write(&at.join("fixed"), "");
        let one = rig
            .ok(
                "mcp_check",
                json!({"provider": "claude", "key": "claude:local-tools"}),
            )
            .await;
        assert_eq!(one["running"], false, "one server does not check them all");
        let o = until(&rig, "the reconnect", |o| {
            mcp(o, "claude:local-tools")["checking"] == false
                && mcp(o, "claude:local-tools")["status"] == "connected"
        })
        .await;
        assert!(mcp(&o, "claude:local-tools")["issue"].is_null());
        for (provider, code, why) in [
            ("gemini", "invalid", "a CLI with no command to check"),
            ("codex", "unavailable", "a CLI that is not installed"),
        ] {
            let got = rig.call("mcp_check", json!({"provider": provider})).await;
            assert_eq!(got.unwrap_err().code(), code, "{why}");
        }
    }

    /// `codex mcp list --json` 처럼 로그인 여부만 준다. 로그인은 터미널이 없어도 주소를 찍고 기다린다.
    const FAKE_CODEX: &str = r##"#!/bin/sh
auth() { if grep -qxF "$1" "$HOME/logged-in" 2>/dev/null; then echo o_auth; else echo not_logged_in; fi; }
case "$1 $2" in
"mcp list")
  printf '[{"name":"demo","enabled":true,"transport":{"type":"stdio","command":"/usr/local/bin/demo-server","args":["--token","SECRET-CODEX-ARG"]},"auth_status":"unsupported"},'
  printf '{"name":"remote","enabled":false,"transport":{"type":"streamable_http","url":"https://codex.example.org/mcp"},"auth_status":"%s"}]\n' "$(auth remote)"
  ;;
"mcp login")
  echo "Authorize \`$3\` by opening this URL in your browser:"
  echo "https://auth.example.com/authorize?state=abc"
  while [ ! -f "$HOME/approve-$3" ]; do sleep 0.1; done
  echo "$3" >> "$HOME/logged-in"
  echo "Successfully logged in to MCP server '$3'."
  ;;
esac
"##;

    #[tokio::test]
    async fn codex_signs_in_with_its_own_command() {
        if !tting_task_manager_platform::runs_shebang_scripts() {
            return;
        }
        let home = Home {
            dir: tempfile::tempdir().unwrap(),
        }
        .with_codex();
        let at = home.path().to_path_buf();
        let bin = at.join(".local/bin/codex");
        write(&bin, FAKE_CODEX);
        tting_task_manager_platform::set_executable(&bin).unwrap();
        let rig = Rig::new(home).await;

        let o = rig.ok("overview", json!({})).await;
        assert_eq!(o["mcp_checks"][0]["provider"], "codex");
        rig.ok("mcp_check", json!({"provider": "codex"})).await;
        let o = until(&rig, "the codex check", |o| {
            o["mcp_checks"][0]["running"] == false
        })
        .await;
        no_secrets("codex servers", &o["mcp"]);
        let remote = mcp(&o, "codex:remote");
        assert_eq!(
            json!([remote["status"], remote["needs_login"], remote["can_login"]]),
            json!(["needs_login", true, true])
        );
        let demo = mcp(&o, "codex:demo");
        assert_eq!(
            json!([demo["status"], demo["can_login"]]),
            json!(["unchecked", false])
        );

        rig.ok("mcp_login", json!({"key": "codex:remote"})).await;
        until(&rig, "the codex sign-in address", |o| {
            mcp(o, "codex:remote")["login"]["url"] == URL
        })
        .await;
        write(&at.join("approve-remote"), "");
        let o = until(&rig, "the codex sign-in", |o| {
            mcp(o, "codex:remote")["login"].is_null()
        })
        .await;
        assert_eq!(mcp(&o, "codex:remote")["status"], "connected");
    }
}
