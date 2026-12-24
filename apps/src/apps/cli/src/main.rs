//! `tting-task-manager` 명령줄 도구. 앱 서버 RPC 를 부른다 (서버가 꺼져 있으면 알려 준다).

mod mcp;
mod usage_hook;

use std::time::Duration;

use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use tting_task_manager_server_kit::AgentClient;

const HEALTH_TIMEOUT: Duration = Duration::from_secs(5);
/// `eval build` · `eval answers` 는 문제마다 모델을 부른다. 문제 100개에 몇 분이 걸린다.
const EVAL_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Parser)]
#[command(name = "tting-task-manager", version = tting_task_manager_base::VERSION, about = "tting-task-manager command line")]
struct Cli {
    /// 문구 언어 (en · ja · zh-Hans · ko · es · fr · pt-BR). 없으면 설정 언어.
    #[arg(long, global = true)]
    lang: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 앱 서버 상태
    Health,
    /// 설정 보기 (비밀은 있는지만)
    Settings,
    /// RPC 를 직접 부른다: `tting-task-manager call settings.get '{}'`
    Call {
        method: String,
        args: Option<String>,
    },
    /// 셋업 폴더 위치
    Paths,
    /// 진단 (실패가 있으면 exit 1)
    Doctor,
    /// 맡긴 일 · 대화 다루기 (`work.*`): `tting-task-manager work overview` · `tting-task-manager work inspect '{"run":"..."}'`
    Work {
        /// overview · inspect · trace · engine · handoff · run-control · chat-control · task-board
        action: String,
        args: Option<String>,
    },
    /// workspace · project 내려받기 (`projects.sync`)
    Sync { project: Option<String> },
    /// DB 백업 (`~/.tting/data/backup/<날짜>/`)
    Backup,
    /// 검색 품질 평가. build 는 내 지식으로 문제를 만들고, run 은 검색을, answers 는 답을 채점한다. compare 는 기준선보다 나빠지면 exit 1
    Eval {
        #[arg(value_parser = ["run", "baseline", "compare", "misses", "build", "answers"])]
        action: String,
    },
    /// 지식 그래프를 vault 파일 · 스냅샷에서 다시 만든다 (`kg.rebuild`)
    Kg {
        #[arg(value_parser = ["rebuild"])]
        action: String,
    },
    /// 연결한 계정의 접근 토큰을 표준 출력으로 (플러그인 CLI 심용). 앱 서버가 꺼져 있으면 키 저장소를 읽기만 한다
    AccountToken {
        account: String,
        /// 이 MCP 주소용 토큰만
        #[arg(long)]
        resource: Option<String>,
    },
    /// 플러그인의 독립 stdio MCP 를 띄운다 (앱 서버가 꺼져 있어도 된다): `tting-task-manager plugin-mcp hello`
    PluginMcp { id: String },
    /// 에이전트의 hook 이 부른다: 표준 입력의 사건에서 쓴 스킬 · MCP 의 이름만 남긴다
    UsageHook { agent: String },
    /// stdio MCP ↔ 앱 서버 HTTP MCP 중계 (기본 `/mcp/connect`)
    Mcp {
        #[arg(long, default_value = mcp::DEFAULT_PATH)]
        path: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tting_task_manager_platform::sandbox::run_launcher_if_requested();
    let cli = Cli::parse();
    let paths = tting_task_manager_config::Paths::from_env();
    if let Cmd::UsageHook { agent } = &cli.cmd {
        usage_hook::run(&paths, agent);
        return Ok(());
    }
    let config = tting_task_manager_config::load(&paths).unwrap_or_default();
    let sys = tting_task_manager_platform::system_locale();
    let lang = tting_task_manager_i18n::resolve_language(
        cli.lang.as_deref().or(config.language()),
        sys.as_deref(),
    );
    let app = config.ports.app_url();
    let server = Server {
        client: AgentClient::new(&app, tting_task_manager_server_kit::DEFAULT_TIMEOUT),
        lang: &lang,
    };
    match cli.cmd {
        Cmd::Health => {
            let http = tting_task_manager_server_kit::loopback_client(Some(HEALTH_TIMEOUT));
            for (name, base) in [("app", &app)] {
                let r = http.get(format!("{base}/api/v1/health")).send().await;
                match r {
                    Ok(r) => println!("{name}: {}", r.text().await.unwrap_or_default()),
                    Err(_) => println!("{name}: offline ({base})"),
                }
            }
        }
        Cmd::Paths => {
            println!("home      {}", paths.home.display());
            println!("config    {}", paths.config_file().display());
            println!("vault     {}", paths.vault_root().display());
            println!("workspace {}", paths.workspaces_root().display());
        }
        Cmd::Settings => print(&server.call("settings.get", json!({})).await?),
        Cmd::Doctor => {
            let v = server.call("doctor.run", json!({})).await?;
            let failed = v["checks"]
                .as_array()
                .is_some_and(|c| c.iter().any(|c| c["ok"] == false));
            print(&v);
            if failed {
                std::process::exit(1);
            }
        }
        Cmd::Work { action, args } => {
            let a: Value = match args {
                Some(s) => serde_json::from_str(&s)?,
                None => json!({}),
            };
            let method = format!("work.{}", action.replace('-', "_"));
            print(&server.call(&method, a).await?);
        }
        Cmd::Sync { project } => print(
            &server
                .call("projects.sync", json!({ "project": project }))
                .await?,
        ),
        Cmd::Backup => print(&server.call("doctor.backup", json!({})).await?),
        Cmd::Eval { action } => {
            let server = match action.as_str() {
                "build" | "answers" => Server {
                    client: AgentClient::new(&app, EVAL_TIMEOUT),
                    lang: &lang,
                },
                _ => server,
            };
            let v = server.call(&format!("eval.{action}"), json!({})).await?;
            print(&v);
            if v["comparison"]["regressed"] == true {
                std::process::exit(1);
            }
        }
        Cmd::Kg { action } => print(&server.call(&format!("kg.{action}"), json!({})).await?),
        Cmd::UsageHook { .. } => {}
        Cmd::Mcp { path } => {
            let url = format!("{app}{path}");
            mcp::bridge(
                &url,
                tokio::io::BufReader::new(tokio::io::stdin()),
                tokio::io::stdout(),
            )
            .await?;
        }
        Cmd::AccountToken { account, resource } => {
            use tting_task_manager_accounts::client::{AppServerTokens, Tokens};
            let store = std::sync::Arc::new(tting_task_manager_secrets::KeyringStore::new());
            let token = AppServerTokens::new(&app)
                .fallback(
                    store,
                    tting_task_manager_config::load(&paths).unwrap_or_default(),
                )
                .access_token(&account, resource.as_deref())
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{token}");
        }
        Cmd::PluginMcp { id } => {
            let first = plugin_secrets(&app, &paths, &id)
                .await
                .map_err(|e| anyhow::anyhow!("{}", localized(&e, &lang, e.to_string())))?;
            match tting_task_manager_plugins::shim::run(&paths, first, &id, &lang).await {
                Ok(code) => std::process::exit(code),
                Err(e) => anyhow::bail!("{}", localized(&e, &lang, e.to_string())),
            }
        }
        Cmd::Call { method, args } => {
            let a: Value = match args {
                Some(s) => serde_json::from_str(&s)?,
                None => json!({}),
            };
            print(&server.call(&method, a).await?);
        }
    }
    Ok(())
}

/// 앱 서버가 켜져 있으면 내부 RPC, 꺼져 있을 때만 키 저장소를 직접 읽는다.
async fn plugin_secrets(
    app: &str,
    paths: &tting_task_manager_config::Paths,
    id: &str,
) -> tting_task_manager_base::AppResult<serde_json::Map<String, Value>> {
    let internal = AgentClient::new(app, tting_task_manager_server_kit::DEFAULT_TIMEOUT)
        .path(tting_task_manager_server_kit::INTERNAL_PATH)
        .keys(&[
            "server.error.plugin_not_installed",
            "server.error.keyring_timed_out",
            "server.error.keyring_unavailable",
        ]);
    match internal
        .call_if_up(
            tting_task_manager_plugins::SECRETS_METHOD,
            json!({ "id": id }),
        )
        .await?
    {
        Some(Value::Object(m)) => Ok(m),
        Some(_) => Err(tting_task_manager_base::AppError::internal(
            "plugins.secrets: not an object",
        )),
        None => {
            let store = tting_task_manager_secrets::KeyringStore::new();
            tting_task_manager_plugins::shim::declared_secrets(paths, &store, id).await
        }
    }
}

struct Server<'a> {
    client: AgentClient,
    lang: &'a str,
}

impl Server<'_> {
    async fn call(&self, method: &str, args: Value) -> anyhow::Result<Value> {
        self.client
            .call(Some(self.lang), method, args)
            .await
            .map_err(|e| anyhow::anyhow!("{}", localized(&e, self.lang, e.text().to_string())))
    }
}

fn localized(e: &tting_task_manager_base::AppError, lang: &str, plain: String) -> String {
    match e.key() {
        Some(k) => {
            let vars = e.vars().clone().into_iter().collect();
            tting_task_manager_i18n::Catalog::embedded().t(lang, k, &vars)
        }
        None => plain,
    }
}

fn print(v: &Value) {
    println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parses(args: &[&str]) {
        if let Err(e) = Cli::try_parse_from(["tting-task-manager"].iter().chain(args)) {
            panic!("{args:?}: {e}");
        }
    }

    /// 데스크톱의 「명령줄」 화면이 누르면 바로 돌리는 명령.
    #[test]
    fn every_command_on_the_screen_exists() {
        let screen = include_str!("../../desktop/src/screens/settings/commands.ts");
        let mut seen = 0;
        for line in screen.lines().filter_map(|l| l.split_once("cmd: ")) {
            let quoted = line.1;
            let quote = quoted.chars().next().unwrap_or_default();
            let end = quoted.rfind(quote).unwrap_or_default();
            let Some(cmd) = quoted
                .get(1..end)
                .and_then(|c| c.strip_prefix("tting-task-manager "))
            else {
                continue;
            };
            let (words, json) = cmd
                .split_once(" '")
                .map_or((cmd, None), |(w, j)| (w, Some(j.trim_end_matches('\''))));
            let args: Vec<&str> = words.split(' ').chain(json).collect();
            if let Some(j) = json {
                assert!(serde_json::from_str::<Value>(j).is_ok(), "{cmd}");
            }
            parses(&args);
            seen += 1;
        }
        assert!(seen >= 10, "{seen}");
    }

    #[test]
    fn every_command_that_needs_a_yes_exists() {
        let danger: Vec<Vec<String>> =
            serde_json::from_str(include_str!("../../desktop/src/shell/cli-danger.json")).unwrap();
        for row in danger {
            // `call` 과 `work` 는 이름을 서버가 본다
            let second = match row[0].as_str() {
                "call" | "work" => "x",
                _ => row[1].as_str(),
            };
            parses(&[&row[0], second]);
        }
    }
}
