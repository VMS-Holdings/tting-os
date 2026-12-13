//! `tting-os` 명령줄 도구. 앱 서버 RPC 를 부른다 (서버가 꺼져 있으면 알려 준다).

mod mcp;

use clap::{Parser, Subcommand};
use serde_json::{Value, json};

#[derive(Parser)]
#[command(name = "tting-os", version = tting_os_base::VERSION, about = "tting-os command line")]
struct Cli {
    /// 문구 언어 (en · ja · zh-Hans · ko · es · fr · pt-BR). 없으면 설정 언어.
    #[arg(long, global = true)]
    lang: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 앱 서버 · memory 서버 상태
    Health,
    /// 설정 보기 (비밀은 있는지만)
    Settings,
    /// RPC 를 직접 부른다: `tting-os call settings.get '{}'`
    Call {
        method: String,
        args: Option<String>,
    },
    /// 셋업 폴더 위치
    Paths,
    /// 진단 (실패가 있으면 exit 1)
    Doctor,
    /// 맡긴 일 · 대화 다루기 (`work.*`): `tting-os work overview` · `tting-os work inspect '{"run":"..."}'`
    Work {
        /// overview · inspect · trace · engine · handoff · run-control · chat-control · task-board · call
        action: String,
        args: Option<String>,
    },
    /// workspace · project 내려받기 (`projects.sync`)
    Sync { project: Option<String> },
    /// DB 백업 (`~/.tting/data/backup/<날짜>/`)
    Backup,
    /// 연결한 계정의 접근 토큰을 표준 출력으로 (플러그인 CLI 심용). 앱 서버가 꺼져 있으면 키 저장소를 읽기만 한다
    AccountToken {
        account: String,
        /// 이 MCP 주소용 토큰만
        #[arg(long)]
        resource: Option<String>,
    },
    /// 플러그인의 독립 stdio MCP 를 띄운다 (앱 서버가 꺼져 있어도 된다): `tting-os plugin-mcp hello`
    PluginMcp { id: String },
    /// stdio MCP ↔ 앱 서버 HTTP MCP 중계 (기본 `/mcp/connect`)
    Mcp {
        #[arg(long, default_value = mcp::DEFAULT_PATH)]
        path: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let paths = tting_os_config::Paths::from_env();
    let config = tting_os_config::load(&paths).unwrap_or_default();
    let sys = tting_os_platform::system_locale();
    let lang =
        tting_os_i18n::resolve_language(cli.lang.as_deref().or(config.language()), sys.as_deref());
    let port = |var, p| tting_os_base::ports::env_port(var, p);
    let app = format!(
        "http://{}:{}",
        tting_os_base::ports::HOST,
        port("TTING_OS_APP_PORT", config.ports.app)
    );
    let memory = format!(
        "http://{}:{}",
        tting_os_base::ports::HOST,
        port("TTING_OS_MEMORY_PORT", config.ports.memory)
    );
    let http = reqwest::Client::new();
    match cli.cmd {
        Cmd::Health => {
            for (name, base) in [("app", &app), ("memory", &memory)] {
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
        Cmd::Settings => print(call(&http, &app, &lang, "settings.get", json!({})).await?),
        Cmd::Doctor => {
            let v = call(&http, &app, &lang, "doctor.run", json!({})).await?;
            let failed = v["checks"]
                .as_array()
                .is_some_and(|c| c.iter().any(|c| c["ok"] == false));
            print(v);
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
            print(call(&http, &app, &lang, &method, a).await?);
        }
        Cmd::Sync { project } => print(
            call(
                &http,
                &app,
                &lang,
                "projects.sync",
                json!({ "project": project }),
            )
            .await?,
        ),
        Cmd::Backup => print(call(&http, &app, &lang, "doctor.backup", json!({})).await?),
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
            use tting_os_accounts::client::{AppServerTokens, Tokens};
            let store = std::sync::Arc::new(tting_os_secrets::KeyringStore::new());
            let token = AppServerTokens::new(store, &app)
                .access_token(&account, resource.as_deref())
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{token}");
        }
        Cmd::PluginMcp { id } => {
            let secrets = tting_os_secrets::KeyringStore::new();
            match tting_os_plugins::shim::run(&paths, &secrets, &id, &lang).await {
                Ok(code) => std::process::exit(code),
                Err(e) => {
                    let msg = match e.key() {
                        Some(k) => {
                            let vars = e.vars().clone().into_iter().collect();
                            tting_os_i18n::Catalog::embedded().t(&lang, k, &vars)
                        }
                        None => e.to_string(),
                    };
                    anyhow::bail!("{msg}")
                }
            }
        }
        Cmd::Call { method, args } => {
            let a: Value = match args {
                Some(s) => serde_json::from_str(&s)?,
                None => json!({}),
            };
            print(call(&http, &app, &lang, &method, a).await?);
        }
    }
    Ok(())
}

async fn call(
    http: &reqwest::Client,
    base: &str,
    lang: &str,
    method: &str,
    args: Value,
) -> anyhow::Result<Value> {
    let r = http
        .post(format!("{base}/agent/call"))
        .header("x-tting-os-lang", lang)
        .json(&json!({ "method": method, "args": args }))
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("app server offline ({base})"))?;
    let v: Value = r.json().await?;
    if v["ok"] == true {
        Ok(v["value"].clone())
    } else {
        anyhow::bail!("{}", v["error"]["message"].as_str().unwrap_or("error"))
    }
}

fn print(v: Value) {
    println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
}
