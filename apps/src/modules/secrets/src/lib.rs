//! OS 키 저장소. 비밀을 다루는 유일한 모듈이다.
//!
//! - 비밀은 [`SecretString`] 으로만 들고 다닌다. `Debug` 는 `***`, `Display` · `Serialize` 는 없다.
//! - 키 이름 목록은 키 저장소에 값 없이 한 항목(`index`)으로 따로 둔다. OS 저장소들이 "접두사로 찾기"를 같은 방식으로 주지 않기 때문이다.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use tting_os_base::{AppError, AppResult};
use zeroize::Zeroize;

pub const SERVICE: &str = tting_os_platform::APP_ID;

/// 비밀 값. 로그 · 응답 · 이벤트로 새지 않게 출력 · 직렬화를 막는다.
pub struct SecretString(String);

impl SecretString {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }
    /// 실제 값. HTTP 헤더 · 자식 프로세스 표준 입력처럼 값을 넘기는 자리에서만 부른다.
    pub fn expose(&self) -> &str {
        &self.0
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Clone for SecretString {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretString(***)")
    }
}

impl<'de> serde::Deserialize<'de> for SecretString {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(SecretString)
    }
}

/// 키 저장소 항목 이름. 소문자 · `/` 구분 (`providers/anthropic/api_key`).
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct SecretKey(String);

impl SecretKey {
    pub fn parse(s: &str) -> AppResult<Self> {
        let ok = !s.is_empty()
            && s.len() <= 200
            && !s.starts_with('/')
            && !s.ends_with('/')
            && !s.contains("//")
            && s.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '/' | '_' | '-' | '.')
            });
        if ok && s != INDEX_KEY {
            Ok(Self(s.to_string()))
        } else {
            Err(AppError::invalid(format!("secret key: {s}")))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn kind(&self) -> &str {
        self.0.split('/').next().unwrap_or("")
    }
}

impl TryFrom<String> for SecretKey {
    type Error = AppError;
    fn try_from(s: String) -> AppResult<Self> {
        Self::parse(&s)
    }
}

impl From<SecretKey> for String {
    fn from(k: SecretKey) -> String {
        k.0
    }
}

impl fmt::Display for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

const INDEX_KEY: &str = "index";

#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn get(&self, key: &SecretKey) -> AppResult<Option<SecretString>>;
    async fn set(&self, key: &SecretKey, value: SecretString) -> AppResult<()>;
    async fn delete(&self, key: &SecretKey) -> AppResult<()>;
    /// 값은 돌려주지 않는다.
    async fn list(&self, prefix: &str) -> AppResult<Vec<SecretKey>>;
}

/// OS 키 저장소 (macOS Keychain · Windows Credential Manager · Linux Secret Service).
pub struct KeyringStore {
    service: String,
    lock: Arc<tokio::sync::Mutex<()>>,
}

impl KeyringStore {
    pub fn new() -> Self {
        Self::with_service(SERVICE)
    }
    /// 시험은 따로 service 이름을 써서 사용자 항목과 섞이지 않게 한다.
    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    fn entry(&self, account: &str) -> AppResult<keyring::Entry> {
        keyring::Entry::new(&self.service, account).map_err(unavailable)
    }

    fn read_index(&self) -> AppResult<BTreeSet<String>> {
        match self.entry(INDEX_KEY)?.get_password() {
            Ok(s) => Ok(serde_json::from_str(&s).unwrap_or_default()),
            Err(keyring::Error::NoEntry) => Ok(BTreeSet::new()),
            Err(e) => Err(unavailable(e)),
        }
    }

    fn write_index(&self, idx: &BTreeSet<String>) -> AppResult<()> {
        let e = self.entry(INDEX_KEY)?;
        if idx.is_empty() {
            match e.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(err) => Err(unavailable(err)),
            }
        } else {
            let s = serde_json::to_string(idx).map_err(AppError::internal)?;
            e.set_password(&s).map_err(unavailable)
        }
    }

    /// 키 저장소를 쓸 수 있는가 (doctor 가 본다).
    pub async fn probe(&self) -> AppResult<()> {
        let this = self.clone_handle();
        blocking(move || this.read_index().map(|_| ())).await
    }

    fn clone_handle(&self) -> Self {
        Self {
            service: self.service.clone(),
            lock: self.lock.clone(),
        }
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

/// macOS 는 서명이 바뀐 앱이 항목을 읽으면 허락 창을 띄우고 답이 올 때까지 호출을 붙잡는다.
const STORE_WAIT: Duration = Duration::from_secs(30);

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    match tokio::time::timeout(STORE_WAIT, tokio::task::spawn_blocking(f)).await {
        Ok(joined) => joined.map_err(AppError::internal)?,
        Err(_) => Err(AppError::unavailable(format!(
            "OS credential store did not answer within {}s",
            STORE_WAIT.as_secs()
        ))
        .with_key("server.error.keyring_timed_out", Default::default())),
    }
}

fn unavailable(e: impl fmt::Display) -> AppError {
    AppError::unavailable(format!("OS credential store unavailable: {e}"))
        .with_key("server.error.keyring_unavailable", Default::default())
}

#[async_trait]
impl SecretStore for KeyringStore {
    async fn get(&self, key: &SecretKey) -> AppResult<Option<SecretString>> {
        let this = self.clone_handle();
        let k = key.clone();
        blocking(move || match this.entry(k.as_str())?.get_password() {
            Ok(v) => Ok(Some(SecretString(v))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(unavailable(e)),
        })
        .await
    }

    async fn set(&self, key: &SecretKey, value: SecretString) -> AppResult<()> {
        if value.is_empty() {
            return Err(AppError::invalid("empty secret"));
        }
        let _g = self.lock.lock().await;
        let this = self.clone_handle();
        let k = key.clone();
        blocking(move || {
            this.entry(k.as_str())?
                .set_password(value.expose())
                .map_err(unavailable)?;
            let mut idx = this.read_index()?;
            if idx.insert(k.0.clone()) {
                this.write_index(&idx)?;
            }
            Ok(())
        })
        .await
    }

    async fn delete(&self, key: &SecretKey) -> AppResult<()> {
        let _g = self.lock.lock().await;
        let this = self.clone_handle();
        let k = key.clone();
        blocking(move || {
            match this.entry(k.as_str())?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(unavailable(e)),
            }
            let mut idx = this.read_index()?;
            if idx.remove(k.as_str()) {
                this.write_index(&idx)?;
            }
            Ok(())
        })
        .await
    }

    async fn list(&self, prefix: &str) -> AppResult<Vec<SecretKey>> {
        let this = self.clone_handle();
        let prefix = prefix.to_string();
        blocking(move || {
            Ok(this
                .read_index()?
                .into_iter()
                .filter(|k| k.starts_with(&prefix))
                .filter_map(|k| SecretKey::parse(&k).ok())
                .collect())
        })
        .await
    }
}

/// 메모리 저장소. 시험 · 키 저장소가 없는 개발 환경에서만 쓴다 (값은 프로세스가 끝나면 사라진다).
#[derive(Default)]
pub struct MemoryStore {
    items: Mutex<std::collections::BTreeMap<String, SecretString>>,
}

#[async_trait]
impl SecretStore for MemoryStore {
    async fn get(&self, key: &SecretKey) -> AppResult<Option<SecretString>> {
        Ok(self.items.lock().expect("lock").get(key.as_str()).cloned())
    }
    async fn set(&self, key: &SecretKey, value: SecretString) -> AppResult<()> {
        if value.is_empty() {
            return Err(AppError::invalid("empty secret"));
        }
        self.items
            .lock()
            .expect("lock")
            .insert(key.as_str().to_string(), value);
        Ok(())
    }
    async fn delete(&self, key: &SecretKey) -> AppResult<()> {
        self.items.lock().expect("lock").remove(key.as_str());
        Ok(())
    }
    async fn list(&self, prefix: &str) -> AppResult<Vec<SecretKey>> {
        Ok(self
            .items
            .lock()
            .expect("lock")
            .keys()
            .filter(|k| k.starts_with(prefix))
            .filter_map(|k| SecretKey::parse(k).ok())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_never_prints() {
        let s = SecretString::new("sk-ant-very-secret");
        assert_eq!(format!("{s:?}"), "SecretString(***)");
        assert!(!format!("{:?}", Some(&s)).contains("very-secret"));
    }

    #[test]
    fn key_names_are_checked() {
        assert!(SecretKey::parse("providers/anthropic/api_key").is_ok());
        assert_eq!(
            SecretKey::parse("plugins/hello/token").unwrap().kind(),
            "plugins"
        );
        for bad in ["", "/x", "x/", "a//b", "Upper/x", "index", "a b"] {
            assert!(SecretKey::parse(bad).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn memory_store_roundtrip() {
        let s = MemoryStore::default();
        let k = SecretKey::parse("providers/openai/api_key").unwrap();
        s.set(&k, SecretString::new("v")).await.unwrap();
        assert_eq!(s.get(&k).await.unwrap().unwrap().expose(), "v");
        assert_eq!(s.list("providers/").await.unwrap(), vec![k.clone()]);
        s.delete(&k).await.unwrap();
        assert!(s.get(&k).await.unwrap().is_none());
    }

    /// OS 실제 키 저장소. CI 는 세 OS 모두 돌린다 (Linux 는 gnome-keyring 을 띄움).
    /// 로컬에서 키체인 승인 창이 뜨는 것을 피하려고 `TTING_OS_TEST_KEYRING=1` 일 때만 돈다.
    #[tokio::test]
    async fn os_keyring_roundtrip() {
        if std::env::var("TTING_OS_TEST_KEYRING").ok().as_deref() != Some("1") {
            return;
        }
        let service = format!(
            "{SERVICE}.test.{}",
            ulid::Ulid::new().to_string().to_lowercase()
        );
        let s = KeyringStore::with_service(service);
        let k = SecretKey::parse("providers/anthropic/api_key").unwrap();
        s.set(&k, SecretString::new("value-1")).await.unwrap();
        assert_eq!(s.get(&k).await.unwrap().unwrap().expose(), "value-1");
        assert_eq!(s.list("providers/").await.unwrap(), vec![k.clone()]);
        s.delete(&k).await.unwrap();
        assert!(s.get(&k).await.unwrap().is_none());
        assert!(s.list("").await.unwrap().is_empty());
    }
}
