//! macOS Seatbelt 프로필 (`sandbox-exec -p`). 경로는 `-D` 인자로 넘겨 프로필 문자열에 따옴표 처리가 필요 없게 한다.

use std::path::PathBuf;

use super::Sandbox;

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// 모든 플러그인에 같은 바탕: 기본 거부, 시스템 라이브러리 · 글꼴 · 시간대 · 인증서 설정만 읽기.
const BASE: &str = r#"(version 1)
(deny default)
(allow process-fork)
(allow signal (target same-sandbox))
(allow process-info* (target same-sandbox))
(allow sysctl-read)
(allow file-read-metadata)
(allow file-read*
  (literal "/")
  (subpath "/usr/lib")
  (subpath "/usr/share")
  (subpath "/System")
  (subpath "/Library/Fonts")
  (subpath "/private/etc")
  (subpath "/private/var/db/timezone")
  (literal "/dev/null")
  (literal "/dev/zero")
  (literal "/dev/random")
  (literal "/dev/urandom"))
(allow file-map-executable (subpath "/usr/lib") (subpath "/System"))
(allow file-write-data (literal "/dev/null"))
"#;

/// 이름 풀이(DNS) · 네트워크 설정을 읽는 서비스만. 키체인(`com.apple.SecurityServer`)은 넣지 않는다.
const NETWORK: &str = r#"(allow network-outbound)
(allow system-socket)
(allow mach-lookup
  (global-name "com.apple.SystemConfiguration.DNSConfiguration")
  (global-name "com.apple.SystemConfiguration.configd")
  (global-name "com.apple.dnssd.service")
  (global-name "com.apple.networkd")
  (global-name "com.apple.trustd")
  (global-name "com.apple.trustd.agent"))
"#;

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) fn profile(sb: &Sandbox) -> (String, Vec<(String, PathBuf)>) {
    let mut text = String::from(BASE);
    let mut params = Vec::new();
    for (prefix, ops, list) in [
        (
            "EXEC",
            "process-exec file-map-executable file-read*",
            &sb.exec,
        ),
        ("READ", "file-read*", &sb.read),
        ("WRITE", "file-read* file-write*", &sb.write),
    ] {
        for (n, p) in list.iter().enumerate() {
            let key = format!("{prefix}{n}");
            text.push_str(&format!("(allow {ops} (subpath (param \"{key}\")))\n"));
            params.push((key, p.clone()));
        }
    }
    if sb.network {
        text.push_str(NETWORK);
    }
    (text, params)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_lists_every_path_as_param() {
        let sb = Sandbox {
            exec: vec![PathBuf::from("/b")],
            write: vec![PathBuf::from("/d \"x\"")],
            ..Default::default()
        };
        let (text, params) = profile(&sb);
        assert!(text.starts_with("(version 1)\n(deny default)"));
        assert!(text.contains(
            "(allow process-exec file-map-executable file-read* (subpath (param \"EXEC0\")))"
        ));
        assert!(text.contains("(allow file-read* file-write* (subpath (param \"WRITE0\")))"));
        assert!(!text.contains("network-outbound"));
        assert!(
            !text.contains("\\\"x"),
            "경로는 프로필 문자열에 들어가지 않는다"
        );
        assert_eq!(params[1], ("WRITE0".into(), PathBuf::from("/d \"x\"")));
        let (with_net, _) = profile(&Sandbox {
            network: true,
            ..sb
        });
        assert!(with_net.contains("(allow network-outbound)"));
        assert!(!with_net.contains("SecurityServer"));
    }
}
