//! tting 토큰 요청에 싣는 이 컴퓨터의 정보. 기기 고유값은 비밀 파일 암호 키의 재료라 HMAC 으로만 내보낸다.

use std::path::Path;
use std::time::Duration;

use ring::hmac;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_platform::{Machine, device_id, machine};

const LABEL: &str = "ai.tting.os/device/v1\0";
const ID_FILE: &str = "device-id";
const MAX_CHARS: usize = 199;
const READ_TIMEOUT: Duration = Duration::from_secs(10);

/// 읽지 못한 칸은 뺀다. 식별값을 만들 수 없거나 너무 오래 걸리면 비운다(로그인 · 갱신은 막지 않는다).
pub(crate) async fn fields(home: &Path) -> Vec<(String, String)> {
    let home = home.to_path_buf();
    let read = tokio::task::spawn_blocking(move || Some(form(id(device_id(), &home)?, machine())));
    match tokio::time::timeout(READ_TIMEOUT, read).await {
        Ok(Ok(Some(f))) => f,
        _ => {
            tracing::warn!("this computer could not be identified; signing in without it");
            Vec::new()
        }
    }
}

/// tting 로그인에 싣는 것과 같은 이 컴퓨터의 식별값.
pub async fn install_id(home: &Path) -> Option<String> {
    let home = home.to_path_buf();
    let read = tokio::task::spawn_blocking(move || id(device_id(), &home));
    tokio::time::timeout(READ_TIMEOUT, read).await.ok()?.ok()?
}

fn id(unique: Option<String>, home: &Path) -> Option<String> {
    let Some(unique) = unique else {
        return saved_id(home);
    };
    let key = hmac::Key::new(hmac::HMAC_SHA256, unique.as_bytes());
    let msg = format!("{LABEL}{}", home.display());
    Some(hex::encode(hmac::sign(&key, msg.as_bytes())))
}

fn saved_id(home: &Path) -> Option<String> {
    let file = home.join("data").join(ID_FILE);
    if let Ok(saved) = std::fs::read_to_string(&file)
        && !saved.trim().is_empty()
    {
        return Some(saved.trim().to_string());
    }
    let id = tting_task_manager_base::ids::new_uuid();
    std::fs::create_dir_all(file.parent()?).ok()?;
    std::fs::write(&file, &id).ok()?;
    Some(id)
}

fn form(id: String, m: Machine) -> Vec<(String, String)> {
    let optional = [
        ("device_name", m.name),
        ("device_model", m.model),
        ("device_os_version", m.os_version),
        ("device_arch", Some(m.arch.to_string())),
        (
            "app_version",
            Some(tting_task_manager_base::VERSION.to_string()),
        ),
    ];
    let mut f = vec![
        ("device_id".to_string(), id),
        ("device_platform".into(), m.platform.into()),
    ];
    f.extend(
        optional
            .into_iter()
            .filter_map(|(k, v)| Some((k.to_string(), clip_line(&v?, MAX_CHARS)))),
    );
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIQUE: &str = "0000AAAA-0000-0000-0000-00000000BBBB";

    #[test]
    fn the_id_is_an_hmac_of_the_home_folder() {
        let of = |unique: &str, home: &str| id(Some(unique.into()), Path::new(home)).unwrap();
        let a = of(UNIQUE, "/Users/ada/.tting");
        assert_eq!(
            a,
            "a4cf359c8f9cdfb669d6eaf2cc76f34c12a84fc1924714cc6173dcb8b8c57a59"
        );
        assert_eq!(a, of(UNIQUE, "/Users/ada/.tting"));
        assert_ne!(a, of(UNIQUE, "/Users/ada/.tting-dev"));
        assert_ne!(a, of("other", "/Users/ada/.tting"));
    }

    /// 앱 이름이 바뀌어도 같은 컴퓨터는 같은 식별값을 낸다. 재료의 이름표는 이름을 바꾸기 전 그대로여야 한다.
    #[test]
    fn the_same_computer_keeps_its_id_after_the_app_was_renamed() {
        let home = "/Users/ada/.tting";
        let label_before_the_rename = "ai.tting.os/device/v1\0";
        let key = hmac::Key::new(hmac::HMAC_SHA256, UNIQUE.as_bytes());
        let msg = format!("{label_before_the_rename}{home}");
        let before = hex::encode(hmac::sign(&key, msg.as_bytes()));
        assert_eq!(id(Some(UNIQUE.into()), Path::new(home)).unwrap(), before);
        assert_eq!(
            before,
            "a4cf359c8f9cdfb669d6eaf2cc76f34c12a84fc1924714cc6173dcb8b8c57a59"
        );
    }

    #[test]
    fn without_a_unique_value_a_made_id_is_kept_in_the_data_folder() {
        let home = tempfile::tempdir().unwrap();
        let made = id(None, home.path()).unwrap();
        assert_eq!(made.len(), 36);
        assert_eq!(id(None, home.path()).unwrap(), made);
        let file = home.path().join("data").join(ID_FILE);
        assert_eq!(std::fs::read_to_string(file).unwrap(), made);
    }

    #[test]
    fn unread_fields_are_left_out_and_long_ones_are_cut() {
        let f = form(
            "id".into(),
            Machine {
                platform: "LINUX",
                name: Some("가".repeat(300)),
                model: None,
                os_version: Some("Ubuntu 24.04.3 LTS".into()),
                arch: "x64",
            },
        );
        let keys: Vec<&str> = f.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "device_id",
                "device_platform",
                "device_name",
                "device_os_version",
                "device_arch",
                "app_version"
            ]
        );
        assert_eq!(f[2].1.chars().count(), 200);
    }
}
