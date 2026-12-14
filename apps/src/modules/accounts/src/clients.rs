//! `oauth_clients` 캐시: DCR 로 받은 클라이언트 ID · "내 앱" 클라이언트 ID. 비밀은 두지 않는다.
//! `app.sqlite` 가 없으면 프로세스 메모리에만 둔다.

use std::sync::Mutex;

use async_trait::async_trait;
use tting_os_base::AppResult;
use tting_os_db::{Ms, Store, exec, first};

#[async_trait]
pub trait ClientCache: Send + Sync {
    /// 같은 인가 서버 · 같은 리디렉트 URI 로 등록한 DCR 클라이언트.
    async fn dcr(&self, issuer: &str, redirect_uri: &str) -> AppResult<Option<String>>;
    /// 그 인가 서버의 옛 등록(다른 포트)은 지운다.
    async fn put_dcr(
        &self,
        provider: &str,
        issuer: &str,
        redirect_uri: &str,
        client_id: &str,
    ) -> AppResult<()>;
    async fn delete_client(&self, client_id: &str) -> AppResult<()>;
    async fn my_app(&self, provider: &str) -> AppResult<Option<String>>;
    async fn set_my_app(&self, provider: &str, client_id: &str) -> AppResult<()>;
}

#[derive(Clone)]
struct Row {
    provider: String,
    method: &'static str,
    issuer: String,
    redirect_uri: String,
    client_id: String,
}

#[derive(Default)]
pub struct MemoryClientCache(Mutex<Vec<Row>>);

impl MemoryClientCache {
    fn rows(&self) -> std::sync::MutexGuard<'_, Vec<Row>> {
        self.0.lock().expect("clients lock")
    }
}

#[async_trait]
impl ClientCache for MemoryClientCache {
    async fn dcr(&self, issuer: &str, redirect_uri: &str) -> AppResult<Option<String>> {
        Ok(self
            .rows()
            .iter()
            .find(|r| r.method == "dcr" && r.issuer == issuer && r.redirect_uri == redirect_uri)
            .map(|r| r.client_id.clone()))
    }

    async fn put_dcr(
        &self,
        provider: &str,
        issuer: &str,
        redirect_uri: &str,
        client_id: &str,
    ) -> AppResult<()> {
        let mut rows = self.rows();
        rows.retain(|r| !(r.method == "dcr" && r.issuer == issuer));
        rows.push(Row {
            provider: provider.into(),
            method: "dcr",
            issuer: issuer.into(),
            redirect_uri: redirect_uri.into(),
            client_id: client_id.into(),
        });
        Ok(())
    }

    async fn delete_client(&self, client_id: &str) -> AppResult<()> {
        self.rows()
            .retain(|r| !(r.method == "dcr" && r.client_id == client_id));
        Ok(())
    }

    async fn my_app(&self, provider: &str) -> AppResult<Option<String>> {
        Ok(self
            .rows()
            .iter()
            .find(|r| r.method == "my_app" && r.provider == provider)
            .map(|r| r.client_id.clone()))
    }

    async fn set_my_app(&self, provider: &str, client_id: &str) -> AppResult<()> {
        let mut rows = self.rows();
        rows.retain(|r| !(r.method == "my_app" && r.provider == provider));
        rows.push(Row {
            provider: provider.into(),
            method: "my_app",
            issuer: String::new(),
            redirect_uri: String::new(),
            client_id: client_id.into(),
        });
        Ok(())
    }
}

pub struct SqliteClientCache(pub Store);

#[async_trait]
impl ClientCache for SqliteClientCache {
    async fn dcr(&self, issuer: &str, redirect_uri: &str) -> AppResult<Option<String>> {
        let args = (issuer.to_string(), redirect_uri.to_string());
        self.0
            .read(move |c| {
                first(
                    c,
                    "SELECT client_id FROM oauth_clients WHERE method = 'dcr' AND issuer = ?1 AND redirect_uri = ?2",
                    args,
                    |r| r.get(0),
                )
            })
            .await
    }

    async fn put_dcr(
        &self,
        provider: &str,
        issuer: &str,
        redirect_uri: &str,
        client_id: &str,
    ) -> AppResult<()> {
        let row = (
            tting_os_base::ids::new_id(),
            provider.to_string(),
            issuer.to_string(),
            redirect_uri.to_string(),
            client_id.to_string(),
            Ms::now(),
        );
        self.0
            .write(move |tx| {
                exec(
                    tx,
                    "DELETE FROM oauth_clients WHERE method = 'dcr' AND issuer = ?1",
                    [&row.2],
                )?;
                exec(
                    tx,
                    "INSERT INTO oauth_clients (id, provider, method, issuer, redirect_uri, client_id, created_at)
                     VALUES (?1, ?2, 'dcr', ?3, ?4, ?5, ?6)",
                    row,
                )
                .map(drop)
            })
            .await
    }

    async fn delete_client(&self, client_id: &str) -> AppResult<()> {
        let id = client_id.to_string();
        self.0
            .write(move |tx| {
                exec(
                    tx,
                    "DELETE FROM oauth_clients WHERE method = 'dcr' AND client_id = ?1",
                    [id],
                )
                .map(drop)
            })
            .await
    }

    async fn my_app(&self, provider: &str) -> AppResult<Option<String>> {
        let provider = provider.to_string();
        self.0
            .read(move |c| {
                first(
                    c,
                    "SELECT client_id FROM oauth_clients WHERE method = 'my_app' AND provider = ?1",
                    [provider],
                    |r| r.get(0),
                )
            })
            .await
    }

    async fn set_my_app(&self, provider: &str, client_id: &str) -> AppResult<()> {
        let row = (
            tting_os_base::ids::new_id(),
            provider.to_string(),
            client_id.to_string(),
            Ms::now(),
        );
        self.0
            .write(move |tx| {
                exec(
                    tx,
                    "INSERT INTO oauth_clients (id, provider, method, client_id, created_at) VALUES (?1, ?2, 'my_app', ?3, ?4)
                     ON CONFLICT (method, provider, issuer, redirect_uri) DO UPDATE SET client_id = excluded.client_id, created_at = excluded.created_at",
                    row,
                )
                .map(drop)
            })
            .await
    }
}
