//! OS 키 저장소 항목 하나(`vault`)에 모든 비밀을 JSON 묶음으로 둔다.
//! Team ID 없이 서명한 앱은 업데이트마다 항목 수만큼 허락 창이 뜨기 때문이다.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tting_os_base::{AppError, AppResult};
use zeroize::Zeroizing;

use crate::{SecretKey, SecretStore, SecretString, service_name};

const VAULT: &str = "vault";
const LEGACY_INDEX: &str = "index";
const CHUNKED: &str = "parts:";

/// macOS 는 서명이 바뀐 앱이 항목을 읽으면 허락 창을 띄우고 답이 올 때까지 호출을 붙잡는다.
const STORE_WAIT: Duration = Duration::from_secs(30);

type Bundle = BTreeMap<String, SecretString>;

pub(crate) trait Backend: Send + Sync + 'static {
    fn read(&self, account: &str) -> AppResult<Option<String>>;
    fn write(&self, account: &str, value: &str) -> AppResult<()>;
    fn delete(&self, account: &str) -> AppResult<()>;
}

struct OsBackend {
    service: String,
}

impl OsBackend {
    fn entry(&self, account: &str) -> AppResult<keyring::Entry> {
        keyring::Entry::new(&self.service, account).map_err(unavailable)
    }
}

impl Backend for OsBackend {
    fn read(&self, account: &str) -> AppResult<Option<String>> {
        match self.entry(account)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(unavailable(e)),
        }
    }
    fn write(&self, account: &str, value: &str) -> AppResult<()> {
        self.entry(account)?
            .set_password(value)
            .map_err(unavailable)
    }
    fn delete(&self, account: &str) -> AppResult<()> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(unavailable(e)),
        }
    }
}

fn unavailable(e: impl fmt::Display) -> AppError {
    AppError::unavailable(format!("OS credential store unavailable: {e}"))
        .with_key("server.error.keyring_unavailable", Default::default())
}

fn timed_out() -> AppError {
    AppError::unavailable(format!(
        "OS credential store did not answer within {}s",
        STORE_WAIT.as_secs()
    ))
    .with_key("server.error.keyring_timed_out", Default::default())
}

/// 값이 한 항목에 넘치면 `vault.<세대>.<n>` 조각으로 나누고 `vault` 에는 `parts:<세대>:<개수>` 만 둔다.
/// 세대를 바꿔 쓰므로 쓰다 멈춰도 `vault` 가 가리키는 앞 세대는 온전하다.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Layout {
    generation: u64,
    parts: usize,
}

fn part(generation: u64, i: usize) -> String {
    format!("{VAULT}.{generation}.{i}")
}

fn read_blob(b: &dyn Backend) -> AppResult<Option<(Zeroizing<String>, Layout)>> {
    let Some(head) = b.read(VAULT)?.map(Zeroizing::new) else {
        return Ok(None);
    };
    let Some(spec) = head.strip_prefix(CHUNKED) else {
        return Ok(Some((head, Layout::default())));
    };
    let bad = || AppError::internal("credential vault: bad chunk header");
    let (g, n) = spec.split_once(':').ok_or_else(bad)?;
    let layout = Layout {
        generation: g.parse().map_err(|_| bad())?,
        parts: n.parse().map_err(|_| bad())?,
    };
    let mut text = Zeroizing::new(String::new());
    for i in 1..=layout.parts {
        let piece = b
            .read(&part(layout.generation, i))?
            .map(Zeroizing::new)
            .ok_or_else(|| AppError::internal(format!("credential vault: part {i} missing")))?;
        text.push_str(&piece);
    }
    Ok(Some((text, layout)))
}

fn split(text: &str, max_utf16: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut units) = (0, 0);
    for (i, c) in text.char_indices() {
        if units + c.len_utf16() > max_utf16 {
            out.push(&text[start..i]);
            (start, units) = (i, 0);
        }
        units += c.len_utf16();
    }
    out.push(&text[start..]);
    out
}

fn write_blob(
    b: &dyn Backend,
    text: &str,
    max_utf16: Option<usize>,
    prev: Layout,
) -> AppResult<Layout> {
    let next = match max_utf16 {
        Some(max) if text.encode_utf16().count() > max => {
            let generation = prev.generation + 1;
            let pieces = split(text, max);
            for (i, p) in pieces.iter().enumerate() {
                b.write(&part(generation, i + 1), p)?;
            }
            b.write(VAULT, &format!("{CHUNKED}{generation}:{}", pieces.len()))?;
            Layout {
                generation,
                parts: pieces.len(),
            }
        }
        _ => {
            b.write(VAULT, text)?;
            Layout {
                generation: prev.generation,
                parts: 0,
            }
        }
    };
    // 새 묶음은 조각이 없거나 새 세대라서 앞 세대 조각은 언제나 쓸모없다.
    if prev.parts > 0 {
        for i in 1..=prev.parts {
            if let Err(e) = b.delete(&part(prev.generation, i)) {
                tracing::debug!(error = %e, "stale vault part not deleted");
            }
        }
    }
    Ok(next)
}

fn encode(items: &Bundle) -> AppResult<Zeroizing<String>> {
    let plain: BTreeMap<&str, &str> = items
        .iter()
        .map(|(k, v)| (k.as_str(), v.expose()))
        .collect();
    serde_json::to_string(&plain)
        .map(Zeroizing::new)
        .map_err(AppError::internal)
}

fn decode(text: &str) -> AppResult<Bundle> {
    serde_json::from_str(text).map_err(|e| AppError::internal(format!("credential vault: {e}")))
}

struct Loaded {
    items: Bundle,
    layout: Layout,
}

fn load(b: &dyn Backend, max_utf16: Option<usize>) -> AppResult<Loaded> {
    match read_blob(b)? {
        Some((text, layout)) => Ok(Loaded {
            items: decode(&text)?,
            layout,
        }),
        None => migrate(b, max_utf16),
    }
}

/// 키마다 항목 하나 + 색인 항목(`index`)이던 옛 모양을 묶음으로 옮긴다. 묶음을 다 쓴 뒤에만 옛 항목을 지운다.
fn migrate(b: &dyn Backend, max_utf16: Option<usize>) -> AppResult<Loaded> {
    let Some(index) = b.read(LEGACY_INDEX)? else {
        return Ok(Loaded {
            items: Bundle::new(),
            layout: Layout::default(),
        });
    };
    let keys: Vec<String> = serde_json::from_str(&index)
        .map_err(|e| AppError::internal(format!("legacy keychain index: {e}")))?;
    let mut items = Bundle::new();
    for k in &keys {
        if let Some(v) = b.read(k)? {
            items.insert(k.clone(), SecretString::new(v));
        }
    }
    let layout = write_blob(b, &encode(&items)?, max_utf16, Layout::default())?;
    for k in keys.iter().map(String::as_str).chain([LEGACY_INDEX]) {
        if let Err(e) = b.delete(k) {
            tracing::warn!(error = %e, "legacy keychain item not deleted");
        }
    }
    tracing::info!(items = items.len(), "legacy keychain items moved into one");
    Ok(Loaded { items, layout })
}

#[derive(Default)]
struct State {
    loaded: Option<Loaded>,
    loading: Option<JoinHandle<AppResult<Loaded>>>,
}

/// OS 키 저장소 (macOS Keychain · Windows Credential Manager · Linux Secret Service).
/// 처음 쓸 때 한 번 읽어 메모리에 두고, 쓰기는 바로 OS 저장소에 반영한다.
pub struct KeyringStore {
    backend: Arc<dyn Backend>,
    max_utf16: Option<usize>,
    state: Mutex<State>,
}

impl KeyringStore {
    pub fn new() -> Self {
        Self::with_service(service_name())
    }

    /// 시험은 따로 service 이름을 써서 사용자 항목과 섞이지 않게 한다.
    pub fn with_service(service: impl Into<String>) -> Self {
        Self::with_backend(
            Arc::new(OsBackend {
                service: service.into(),
            }),
            tting_os_platform::CREDENTIAL_MAX_UTF16,
        )
    }

    pub(crate) fn with_backend(backend: Arc<dyn Backend>, max_utf16: Option<usize>) -> Self {
        Self {
            backend,
            max_utf16,
            state: Mutex::new(State::default()),
        }
    }

    /// 묶음을 읽어 둔다. 허락 창은 이때 한 번 뜬다.
    pub async fn load(&self) -> AppResult<()> {
        self.ready().await.map(|_| ())
    }

    /// 시간이 넘어도 읽기는 계속 돌고, 다음 호출이 같은 읽기를 기다린다(허락 창을 두 번 띄우지 않는다).
    async fn ready(&self) -> AppResult<tokio::sync::MutexGuard<'_, State>> {
        let mut g = self.state.lock().await;
        if g.loaded.is_some() {
            return Ok(g);
        }
        let (b, max) = (self.backend.clone(), self.max_utf16);
        let handle = g
            .loading
            .get_or_insert_with(|| tokio::task::spawn_blocking(move || load(b.as_ref(), max)));
        let joined = tokio::time::timeout(STORE_WAIT, handle)
            .await
            .map_err(|_| timed_out())?;
        g.loading = None;
        g.loaded = Some(joined.map_err(AppError::internal)??);
        Ok(g)
    }

    async fn update(&self, change: impl FnOnce(&mut Bundle) -> bool) -> AppResult<()> {
        let mut g = self.ready().await?;
        let cur = g
            .loaded
            .as_mut()
            .ok_or_else(|| AppError::internal("credential vault not loaded"))?;
        let mut next = cur.items.clone();
        if !change(&mut next) {
            return Ok(());
        }
        let text = encode(&next)?;
        let (b, max, prev) = (self.backend.clone(), self.max_utf16, cur.layout);
        let write = tokio::task::spawn_blocking(move || write_blob(b.as_ref(), &text, max, prev));
        let layout = tokio::time::timeout(STORE_WAIT, write)
            .await
            .map_err(|_| timed_out())?
            .map_err(AppError::internal)??;
        *cur = Loaded {
            items: next,
            layout,
        };
        Ok(())
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl SecretStore for KeyringStore {
    async fn get(&self, key: &SecretKey) -> AppResult<Option<SecretString>> {
        let g = self.ready().await?;
        Ok(g.loaded
            .as_ref()
            .and_then(|l| l.items.get(key.as_str()).cloned()))
    }

    async fn set(&self, key: &SecretKey, value: SecretString) -> AppResult<()> {
        if value.is_empty() {
            return Err(AppError::invalid("empty secret"));
        }
        self.update(|items| {
            if items.get(key.as_str()).map(SecretString::expose) == Some(value.expose()) {
                return false;
            }
            items.insert(key.as_str().to_string(), value);
            true
        })
        .await
    }

    async fn delete(&self, key: &SecretKey) -> AppResult<()> {
        self.update(|items| items.remove(key.as_str()).is_some())
            .await
    }

    async fn list(&self, prefix: &str) -> AppResult<Vec<SecretKey>> {
        let g = self.ready().await?;
        Ok(g.loaded
            .iter()
            .flat_map(|l| l.items.keys())
            .filter(|k| k.starts_with(prefix))
            .filter_map(|k| SecretKey::parse(k).ok())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;

    use super::*;

    #[derive(Default)]
    struct FakeBackend {
        items: StdMutex<BTreeMap<String, String>>,
        reads: StdMutex<HashMap<String, usize>>,
        fail_read: StdMutex<Option<String>>,
    }

    impl FakeBackend {
        fn with(items: &[(&str, &str)]) -> Arc<Self> {
            let b = Self::default();
            b.items
                .lock()
                .unwrap()
                .extend(items.iter().map(|(k, v)| (k.to_string(), v.to_string())));
            Arc::new(b)
        }
        fn raw(&self, account: &str) -> Option<String> {
            self.items.lock().unwrap().get(account).cloned()
        }
        fn accounts(&self) -> Vec<String> {
            self.items.lock().unwrap().keys().cloned().collect()
        }
        fn reads(&self, account: &str) -> usize {
            self.reads
                .lock()
                .unwrap()
                .get(account)
                .copied()
                .unwrap_or(0)
        }
    }

    impl Backend for FakeBackend {
        fn read(&self, account: &str) -> AppResult<Option<String>> {
            *self
                .reads
                .lock()
                .unwrap()
                .entry(account.to_string())
                .or_default() += 1;
            if self.fail_read.lock().unwrap().as_deref() == Some(account) {
                return Err(unavailable("denied"));
            }
            Ok(self.raw(account))
        }
        fn write(&self, account: &str, value: &str) -> AppResult<()> {
            self.items
                .lock()
                .unwrap()
                .insert(account.to_string(), value.to_string());
            Ok(())
        }
        fn delete(&self, account: &str) -> AppResult<()> {
            self.items.lock().unwrap().remove(account);
            Ok(())
        }
    }

    fn key(s: &str) -> SecretKey {
        SecretKey::parse(s).unwrap()
    }

    fn vault_json(b: &FakeBackend) -> serde_json::Value {
        serde_json::from_str(&b.raw(VAULT).unwrap()).unwrap()
    }

    #[tokio::test]
    async fn one_item_holds_every_secret() {
        let b = FakeBackend::with(&[]);
        let s = KeyringStore::with_backend(b.clone(), None);
        s.set(&key("accounts/a/oauth"), SecretString::new("{\"t\":1}"))
            .await
            .unwrap();
        s.set(&key("db/password"), SecretString::new("pw"))
            .await
            .unwrap();
        assert_eq!(b.accounts(), vec![VAULT.to_string()]);
        assert_eq!(
            vault_json(&b),
            serde_json::json!({"accounts/a/oauth": "{\"t\":1}", "db/password": "pw"})
        );
        assert_eq!(
            s.get(&key("db/password")).await.unwrap().unwrap().expose(),
            "pw"
        );
        assert_eq!(
            s.list("accounts/").await.unwrap(),
            vec![key("accounts/a/oauth")]
        );
        s.delete(&key("db/password")).await.unwrap();
        assert!(s.get(&key("db/password")).await.unwrap().is_none());
        assert_eq!(
            vault_json(&b),
            serde_json::json!({"accounts/a/oauth": "{\"t\":1}"})
        );
        assert_eq!(b.reads(VAULT), 1, "읽기는 처음 한 번뿐");

        let again = KeyringStore::with_backend(b.clone(), None);
        assert_eq!(again.list("").await.unwrap(), vec![key("accounts/a/oauth")]);
    }

    #[tokio::test]
    async fn concurrent_writes_keep_every_key() {
        let b = FakeBackend::with(&[]);
        let s = Arc::new(KeyringStore::with_backend(b.clone(), None));
        let tasks: Vec<_> = (0..32)
            .map(|i| {
                let s = s.clone();
                tokio::spawn(async move {
                    s.set(
                        &key(&format!("plugins/p{i}/token")),
                        SecretString::new(format!("v{i}")),
                    )
                    .await
                })
            })
            .collect();
        for t in tasks {
            t.await.unwrap().unwrap();
        }
        assert_eq!(vault_json(&b).as_object().unwrap().len(), 32);
        let fresh = KeyringStore::with_backend(b.clone(), None);
        assert_eq!(fresh.list("plugins/").await.unwrap().len(), 32);
    }

    #[tokio::test]
    async fn large_vault_is_split_and_reassembled() {
        let b = FakeBackend::with(&[]);
        let s = KeyringStore::with_backend(b.clone(), Some(64));
        let long = "가".repeat(40) + &"x".repeat(100);
        s.set(&key("accounts/a/oauth"), SecretString::new(long.clone()))
            .await
            .unwrap();
        assert!(b.raw(VAULT).unwrap().starts_with("parts:1:"));
        for a in b.accounts() {
            assert!(b.raw(&a).unwrap().encode_utf16().count() <= 64, "{a}");
        }
        let fresh = KeyringStore::with_backend(b.clone(), Some(64));
        assert_eq!(
            fresh
                .get(&key("accounts/a/oauth"))
                .await
                .unwrap()
                .unwrap()
                .expose(),
            long
        );
        fresh.delete(&key("accounts/a/oauth")).await.unwrap();
        assert_eq!(b.accounts(), vec![VAULT.to_string()], "옛 조각은 지운다");
        assert_eq!(b.raw(VAULT).unwrap(), "{}");
    }

    #[tokio::test]
    async fn legacy_items_move_into_the_vault() {
        let b = FakeBackend::with(&[
            (
                LEGACY_INDEX,
                r#"["accounts/a/oauth","db/password","gone/key"]"#,
            ),
            ("accounts/a/oauth", "tok"),
            ("db/password", "pw"),
        ]);
        let s = KeyringStore::with_backend(b.clone(), None);
        assert_eq!(
            s.get(&key("accounts/a/oauth"))
                .await
                .unwrap()
                .unwrap()
                .expose(),
            "tok"
        );
        assert_eq!(b.accounts(), vec![VAULT.to_string()]);
        assert_eq!(
            vault_json(&b),
            serde_json::json!({"accounts/a/oauth": "tok", "db/password": "pw"})
        );
    }

    #[tokio::test]
    async fn failed_move_keeps_legacy_items() {
        let b = FakeBackend::with(&[
            (LEGACY_INDEX, r#"["accounts/a/oauth","db/password"]"#),
            ("accounts/a/oauth", "tok"),
            ("db/password", "pw"),
        ]);
        *b.fail_read.lock().unwrap() = Some("db/password".into());
        let s = KeyringStore::with_backend(b.clone(), None);
        assert!(s.get(&key("accounts/a/oauth")).await.is_err());
        assert!(b.raw(VAULT).is_none());
        assert_eq!(b.raw("accounts/a/oauth").as_deref(), Some("tok"));
        assert!(b.raw(LEGACY_INDEX).is_some());

        *b.fail_read.lock().unwrap() = None;
        assert_eq!(
            s.get(&key("db/password")).await.unwrap().unwrap().expose(),
            "pw"
        );
        assert_eq!(b.accounts(), vec![VAULT.to_string()]);
    }

    /// 실제 OS 키 저장소. 로그인 키체인에 시험용 service 로 쓰고 지운다: `cargo test -p tting-os-secrets -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn os_keyring_roundtrip() {
        let service = format!(
            "{}.test.{}",
            crate::SERVICE,
            ulid::Ulid::new().to_string().to_lowercase()
        );
        let os = Arc::new(OsBackend {
            service: service.clone(),
        });
        os.write(LEGACY_INDEX, r#"["providers/anthropic/api_key"]"#)
            .unwrap();
        os.write("providers/anthropic/api_key", "value-0").unwrap();

        let s = KeyringStore::with_service(service.clone());
        let k = key("providers/anthropic/api_key");
        assert_eq!(s.get(&k).await.unwrap().unwrap().expose(), "value-0");
        assert!(os.read(LEGACY_INDEX).unwrap().is_none());
        assert!(os.read(k.as_str()).unwrap().is_none());
        s.set(&k, SecretString::new("value-1")).await.unwrap();
        let fresh = KeyringStore::with_service(service.clone());
        assert_eq!(fresh.get(&k).await.unwrap().unwrap().expose(), "value-1");
        fresh.delete(&k).await.unwrap();
        assert!(fresh.list("").await.unwrap().is_empty());
        os.delete(VAULT).unwrap();
        assert!(os.read(VAULT).unwrap().is_none());
    }
}
