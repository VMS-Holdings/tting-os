//! GitHub 공식 CLI `gh` 의 브라우저 로그인. GitHub 인가 서버는 CIMD · DCR 을 받지 않는다.
//! 로그인마다 빈 설정 폴더를 쓰고 토큰을 옮긴 뒤 지운다. 사용자가 쓰는 `gh` 로그인은 건드리지 않는다.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::process::{Child, ChildStderr, Command};
use tting_task_manager_base::{AppError, AppResult};

use crate::flow::{Connected, Env, Grantee, Outcome, complete, stopped};
use crate::oauth::Grant;
use crate::providers::Method;

pub const BIN: &str = "gh";
const HOST: &str = "github.com";
const CODE_WAIT: Duration = Duration::from_secs(30);
/// GitHub 이 코드를 받아 주는 시간.
const LOGIN_WAIT: Duration = Duration::from_secs(15 * 60);
/// 이 값들이 있으면 `gh` 가 새 로그인을 하지 않는다.
const TOKEN_ENVS: [&str; 5] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
    "GH_HOST",
];

pub fn installed() -> Option<PathBuf> {
    Some(tting_task_manager_platform::resolve_bin(BIN)).filter(|p| p.is_absolute())
}

/// 브라우저에서 로그인을 마치기를 기다리는 일. [`finish`] 로 넘긴다.
pub struct GhWait {
    who: Grantee,
    bin: PathBuf,
    home: tempfile::TempDir,
    child: Child,
    lines: Lines<BufReader<ChildStderr>>,
}

fn command(bin: &Path, home: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(bin);
    tting_task_manager_platform::prepare_tokio_command(&mut cmd);
    for k in TOKEN_ENVS {
        cmd.env_remove(k);
    }
    cmd.args(args)
        .env("GH_CONFIG_DIR", home)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .kill_on_drop(true);
    cmd
}

fn failed(why: &str) -> AppError {
    let why = tting_task_manager_scrub::scrubbed_line(why, 200);
    AppError::unavailable(format!("gh sign-in failed: {why}")).keyed(
        "server.error.gh_login_failed",
        "reason",
        why,
    )
}

/// `! First copy your one-time code: ABCD-1234` 나 새 판의 `! One-time code (ABCD-1234) copied to clipboard` 의 코드.
fn code_in(line: &str) -> Option<&str> {
    let upper = |s: &str| {
        s.len() == 4
            && s.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    };
    line.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric()))
        .find(|w| w.split_once('-').is_some_and(|(a, b)| upper(a) && upper(b)))
}

fn url_in(line: &str) -> Option<&str> {
    line.split_whitespace()
        .find(|w| w.starts_with(&format!("https://{HOST}/")))
}

pub(crate) async fn start(env: &Env, who: Grantee) -> AppResult<(Outcome, GhWait)> {
    let bin = env.gh.clone().ok_or_else(|| {
        AppError::unavailable("gh is not installed")
            .with_key("server.error.gh_missing", Default::default())
    })?;
    let home = tempfile::tempdir().map_err(AppError::internal)?;
    let scopes = who.scope.replace(' ', ",");
    let args = [
        "auth",
        "login",
        "--hostname",
        HOST,
        "--git-protocol",
        "https",
        "--web",
        "--insecure-storage",
        "--scopes",
        &scopes,
    ];
    let mut child = command(&bin, home.path(), &args)
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(&e.to_string()))?;
    let mut lines = BufReader::new(child.stderr.take().expect("piped")).lines();
    let (mut code, mut url, mut last) = (None, None, String::new());
    let read = async {
        while code.is_none() || url.is_none() {
            match lines.next_line().await {
                Ok(Some(line)) => {
                    code = code.take().or_else(|| code_in(&line).map(str::to_string));
                    url = url.take().or_else(|| url_in(&line).map(str::to_string));
                    if !line.trim().is_empty() {
                        last = line;
                    }
                }
                _ => break,
            }
        }
    };
    let _ = tokio::time::timeout(CODE_WAIT, read).await;
    let (Some(user_code), Some(verification_uri)) = (code, url) else {
        return Err(failed(&last));
    };
    Ok((
        Outcome::Device {
            user_code,
            verification_uri,
            method: Method::Gh,
        },
        GhWait {
            who,
            bin,
            home,
            child,
            lines,
        },
    ))
}

/// 브라우저에서 마치기를 기다렸다가 계정을 만든다. 멈춘 자리는 로그에 남긴다.
pub async fn finish(env: &Env, mut w: GhWait) -> AppResult<Connected> {
    let provider = w.who.target.provider.clone();
    let grant = token(&mut w)
        .await
        .map_err(|e| stopped(&provider, "device", e))?;
    complete(env, &w.who, grant).await
}

async fn token(w: &mut GhWait) -> AppResult<Grant> {
    let wait = async {
        let mut last = String::new();
        while let Ok(Some(line)) = w.lines.next_line().await {
            if !line.trim().is_empty() {
                last = line;
            }
        }
        (w.child.wait().await, last)
    };
    let (status, last) = tokio::time::timeout(LOGIN_WAIT, wait)
        .await
        .map_err(|_| failed("timed out"))?;
    if !status.is_ok_and(|s| s.success()) {
        return Err(failed(&last));
    }
    let out = command(
        &w.bin,
        w.home.path(),
        &["auth", "token", "--hostname", HOST],
    )
    .stdout(Stdio::piped())
    .output()
    .await
    .map_err(|e| failed(&e.to_string()))?;
    let token = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || token.is_empty() {
        return Err(failed("no token"));
    }
    Ok(Grant {
        access_token: token,
        refresh_token: None,
        expires_at: None,
        scope: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_code_and_address() {
        assert_eq!(
            code_in("! First copy your one-time code: WDJB-MJH7"),
            Some("WDJB-MJH7")
        );
        assert_eq!(
            code_in("! One-time code (WDJB-MJH7) copied to clipboard"),
            Some("WDJB-MJH7")
        );
        assert_eq!(code_in("! First copy your one-time code:"), None);
        assert_eq!(
            url_in(
                "Open this URL to continue in your web browser: https://github.com/login/device"
            ),
            Some("https://github.com/login/device")
        );
        assert_eq!(url_in("see https://example.com/login/device"), None);
    }
}
