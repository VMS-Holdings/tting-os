//! OS 키 저장소. 비밀을 다루는 유일한 모듈이다.
//!
//! - 비밀은 [`SecretString`] 으로만 들고 다닌다. `Debug` 는 `***`, `Display` · `Serialize` 는 없다.
//! - OS 키 저장소에는 항목 하나만 둔다([`KeyringStore`]). 키 저장소를 여는 프로세스는 앱 서버 하나다.
//!   macOS 는 키체인 대신 `~/.tting/data/<service>.vault` 암호화 파일을 쓴다.

use std::fmt;
use std::sync::Mutex;

use async_trait::async_trait;
use tting_os_base::{AppError, AppResult};
use zeroize::Zeroize;

mod file;
mod vault;

pub use vault::KeyringStore;

pub const SERVICE: &str = tting_os_platform::APP_ID;

/// 설치된 앱(릴리스 빌드 · 기본 홈)만 실제 항목을 쓴다. 개발 빌드나 `TTING_HOME` 을 준 실행은
/// 따로 떨어진 항목을 써서, 서명이 다른 바이너리가 사용자 항목에 닿아 허락 창을 띄우지 않게 한다.
pub fn service_name() -> String {
    if cfg!(debug_assertions) || tting_os_platform::is_dev_home() {
        format!("{SERVICE}.dev")
    } else {
        SERVICE.to_string()
    }
}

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
        if ok {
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

#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn get(&self, key: &SecretKey) -> AppResult<Option<SecretString>>;
    async fn set(&self, key: &SecretKey, value: SecretString) -> AppResult<()>;
    async fn delete(&self, key: &SecretKey) -> AppResult<()>;
    /// 값은 돌려주지 않는다.
    async fn list(&self, prefix: &str) -> AppResult<Vec<SecretKey>>;
}

/// 키 저장소를 열지 않는 프로세스(memory-server)의 자리. 비밀은 앱 서버 내부 RPC 로 받는다.
pub struct AppServerOnly;

fn app_server_only() -> AppError {
    AppError::unavailable("only the app server opens the OS credential store")
}

#[async_trait]
impl SecretStore for AppServerOnly {
    async fn get(&self, _: &SecretKey) -> AppResult<Option<SecretString>> {
        Err(app_server_only())
    }
    async fn set(&self, _: &SecretKey, _: SecretString) -> AppResult<()> {
        Err(app_server_only())
    }
    async fn delete(&self, _: &SecretKey) -> AppResult<()> {
        Err(app_server_only())
    }
    async fn list(&self, _: &str) -> AppResult<Vec<SecretKey>> {
        Err(app_server_only())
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
        for bad in ["", "/x", "x/", "a//b", "Upper/x", "a b"] {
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
}
