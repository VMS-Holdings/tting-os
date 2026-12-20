//! macOS 비밀 묶음 파일 `~/.tting/data/<service>.vault` (0600).
//! 키는 기기 고유값과 홈 경로에서 유도하고 어디에도 저장하지 않는다. 다른 기기로 옮긴 파일 · 백업은 풀리지 않지만,
//! 이 기기에서 이 사용자로 도는 프로세스는 풀 수 있다(키체인처럼 앱별로 막지는 않는다).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::hkdf::{HKDF_SHA256, Salt};
use tting_task_manager_base::{AppError, AppResult};
use zeroize::Zeroizing;

use crate::vault::{Backend, unavailable};

/// 암호 키를 만드는 재료라 앱 이름이 바뀌어도 그대로 둔다. 바꾸면 이미 있는 파일을 풀지 못한다.
const INFO: &[u8] = b"tting-os secrets v1"; // keep-legacy-name
const SALT_LEN: usize = 16;

#[derive(serde::Serialize, serde::Deserialize)]
struct Sealed {
    v: u32,
    salt: String,
    nonce: String,
    data: String,
}

pub(crate) struct FileBackend {
    pub(crate) path: PathBuf,
    /// 키 유도 재료 (기기 고유값 + 홈 경로).
    pub(crate) device: Zeroizing<String>,
}

type Accounts = BTreeMap<String, String>;

fn vault_file(data: &Path, service: &str) -> PathBuf {
    data.join(format!("{service}.vault"))
}

/// 새 파일이 없고 옛 파일만 있으면 옮긴다. 옮기지 못하면 비밀을 잃지 않게 옛 파일을 그대로 쓴다.
fn settled(path: PathBuf, old: PathBuf) -> PathBuf {
    if path.exists() || !old.exists() {
        return path;
    }
    match std::fs::rename(&old, &path) {
        Ok(()) => {
            tracing::info!(file = %path.display(), "secrets file moved to its new name");
            path
        }
        Err(e) => {
            tracing::warn!(error = %e, file = %old.display(), "secrets file kept under its old name");
            old
        }
    }
}

impl FileBackend {
    pub(crate) fn for_service(service: &str, renamed_from: &str) -> AppResult<Self> {
        let home = tting_task_manager_platform::home_dir();
        let device = tting_task_manager_platform::device_id()
            .ok_or_else(|| unavailable("no device id to derive the secrets file key"))?;
        let data = home.join("data");
        Ok(Self {
            path: settled(vault_file(&data, service), vault_file(&data, renamed_from)),
            device: Zeroizing::new(format!("{device}\0{}", home.display())),
        })
    }

    fn key(&self, salt: &[u8]) -> AppResult<LessSafeKey> {
        let prk = Salt::new(HKDF_SHA256, salt).extract(self.device.as_bytes());
        let okm = prk
            .expand(&[INFO], &CHACHA20_POLY1305)
            .map_err(|_| AppError::internal("secrets file: key derivation"))?;
        Ok(LessSafeKey::new(UnboundKey::from(okm)))
    }

    fn open(&self, text: &str) -> AppResult<Zeroizing<Vec<u8>>> {
        let bad = || AppError::internal("secrets file: cannot be decrypted on this device");
        let s: Sealed = serde_json::from_str(text).map_err(|_| bad())?;
        let salt = hex::decode(&s.salt).map_err(|_| bad())?;
        let nonce: [u8; NONCE_LEN] = hex::decode(&s.nonce)
            .ok()
            .and_then(|n| n.try_into().ok())
            .ok_or_else(bad)?;
        let mut data = Zeroizing::new(hex::decode(&s.data).map_err(|_| bad())?);
        let plain = self
            .key(&salt)?
            .open_in_place(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(INFO),
                &mut data,
            )
            .map_err(|_| bad())?
            .len();
        data.truncate(plain);
        Ok(data)
    }

    fn seal(&self, plain: &[u8]) -> AppResult<String> {
        let mut salt = [0u8; SALT_LEN];
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut salt).map_err(AppError::internal)?;
        getrandom::fill(&mut nonce).map_err(AppError::internal)?;
        let mut data = plain.to_vec();
        self.key(&salt)?
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(INFO),
                &mut data,
            )
            .map_err(|_| AppError::internal("secrets file: encrypt"))?;
        serde_json::to_string(&Sealed {
            v: 1,
            salt: hex::encode(salt),
            nonce: hex::encode(nonce),
            data: hex::encode(&data),
        })
        .map_err(AppError::internal)
    }

    /// 풀 수 없는 파일(다른 기기에서 옮겨 온 것 등)은 옆으로 비켜 두고 빈 묶음으로 시작한다.
    fn load(&self) -> AppResult<Accounts> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => Zeroizing::new(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Accounts::new()),
            Err(e) => return Err(unavailable(e)),
        };
        match self.open(&text).and_then(|p| {
            serde_json::from_slice::<Accounts>(&p)
                .map_err(|_| AppError::internal("secrets file: bad JSON"))
        }) {
            Ok(a) => Ok(a),
            Err(e) => {
                let aside = self.path.with_extension(format!(
                    "vault.unreadable-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0)
                ));
                std::fs::rename(&self.path, &aside).map_err(unavailable)?;
                tracing::warn!(error = %e, file = %aside.display(), "secrets file set aside");
                Ok(Accounts::new())
            }
        }
    }

    fn save(&self, accounts: &Accounts) -> AppResult<()> {
        let plain = Zeroizing::new(serde_json::to_vec(accounts).map_err(AppError::internal)?);
        let text = self.seal(&plain)?;
        let dir = self
            .path
            .parent()
            .ok_or_else(|| unavailable("no data dir"))?;
        std::fs::create_dir_all(dir).map_err(unavailable)?;
        let tmp = self.path.with_extension("vault.tmp");
        std::fs::write(&tmp, "").map_err(unavailable)?;
        tting_task_manager_platform::set_private_permissions(&tmp)?;
        std::fs::write(&tmp, text).map_err(unavailable)?;
        std::fs::rename(&tmp, &self.path).map_err(unavailable)
    }
}

impl Backend for FileBackend {
    fn read(&self, account: &str) -> AppResult<Option<String>> {
        Ok(self.load()?.remove(account))
    }
    fn write(&self, account: &str, value: &str) -> AppResult<()> {
        let mut a = self.load()?;
        a.insert(account.to_string(), value.to_string());
        self.save(&a)
    }
    fn delete(&self, account: &str) -> AppResult<()> {
        let mut a = self.load()?;
        if a.remove(account).is_some() {
            self.save(&a)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backend(dir: &std::path::Path, device: &str) -> FileBackend {
        FileBackend {
            path: dir.join("ai.tting.task-manager.vault"),
            device: Zeroizing::new(device.to_string()),
        }
    }

    #[test]
    fn values_are_sealed_and_survive_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let b = backend(dir.path(), "dev-1");
        b.write("vault", r#"{"db/password":"very-secret"}"#)
            .unwrap();
        let raw = std::fs::read_to_string(&b.path).unwrap();
        assert!(!raw.contains("very-secret"));
        assert_eq!(
            backend(dir.path(), "dev-1")
                .read("vault")
                .unwrap()
                .as_deref(),
            Some(r#"{"db/password":"very-secret"}"#)
        );
        b.delete("vault").unwrap();
        assert!(b.read("vault").unwrap().is_none());
    }

    #[test]
    fn a_file_under_the_old_app_name_moves_and_still_opens() {
        let dir = tempfile::tempdir().unwrap();
        let old = vault_file(
            dir.path(),
            &format!("{}.dev", tting_task_manager_base::legacy::APP_ID),
        );
        let new = vault_file(dir.path(), "ai.tting.task-manager.dev");
        let sealed_by_the_old_app = FileBackend {
            path: old.clone(),
            device: Zeroizing::new("dev-1".to_string()),
        };
        sealed_by_the_old_app
            .write("vault", r#"{"accounts/a/oauth":"tok"}"#)
            .unwrap();

        let path = settled(new.clone(), old.clone());
        assert_eq!(path, new);
        assert!(!old.exists());
        let b = FileBackend {
            path,
            device: Zeroizing::new("dev-1".to_string()),
        };
        assert_eq!(
            b.read("vault").unwrap().as_deref(),
            Some(r#"{"accounts/a/oauth":"tok"}"#)
        );
    }

    #[test]
    fn an_old_file_is_left_alone_once_the_new_one_exists() {
        let dir = tempfile::tempdir().unwrap();
        let (new, old) = (dir.path().join("new.vault"), dir.path().join("old.vault"));
        std::fs::write(&new, "new").unwrap();
        std::fs::write(&old, "old").unwrap();
        assert_eq!(settled(new.clone(), old.clone()), new);
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "old");
        assert_eq!(
            settled(dir.path().join("none.vault"), dir.path().join("gone.vault")),
            dir.path().join("none.vault")
        );
    }

    /// 이름을 바꾸기 전 앱이 쓴 파일: 같은 재료로 여기서 따로 잠가 본다.
    #[test]
    fn a_file_sealed_before_the_rename_opens() {
        let (device, salt, nonce) = ("dev-1", [7u8; SALT_LEN], [9u8; NONCE_LEN]);
        let label: &[u8] = b"tting-os secrets v1"; // keep-legacy-name
        let prk = Salt::new(HKDF_SHA256, &salt).extract(device.as_bytes());
        let info = [label];
        let okm = prk.expand(&info, &CHACHA20_POLY1305).unwrap();
        let key = LessSafeKey::new(UnboundKey::from(okm));
        let mut data = br#"{"vault":"{}"}"#.to_vec();
        key.seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(label),
            &mut data,
        )
        .unwrap();
        let text = serde_json::to_string(&Sealed {
            v: 1,
            salt: hex::encode(salt),
            nonce: hex::encode(nonce),
            data: hex::encode(&data),
        })
        .unwrap();

        let dir = tempfile::tempdir().unwrap();
        let b = backend(dir.path(), device);
        std::fs::write(&b.path, text).unwrap();
        assert_eq!(b.read("vault").unwrap().as_deref(), Some("{}"));
    }

    #[test]
    fn file_from_another_device_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        backend(dir.path(), "dev-1").write("vault", "{}").unwrap();
        let other = backend(dir.path(), "dev-2");
        assert!(other.read("vault").unwrap().is_none());
        assert!(!other.path.exists());
        let aside: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("unreadable"))
            .collect();
        assert_eq!(aside.len(), 1);
        other.write("vault", "{}").unwrap();
        assert_eq!(other.read("vault").unwrap().as_deref(), Some("{}"));
    }
}
