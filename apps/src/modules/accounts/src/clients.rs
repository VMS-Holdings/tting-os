//! `oauth_clients` 캐시: DCR 로 받은 클라이언트 ID · "내 앱" 클라이언트 ID. 비밀은 두지 않는다 (01 §3).
//! 앱 DB 가 없으면 프로세스 메모리에만 둔다.

use std::sync::Mutex;

use async_trait::async_trait;
use tting_os_base::AppResult;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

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

    pub fn client_ids(&self) -> Vec<String> {
        self.rows().iter().map(|r| r.client_id.clone()).collect()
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

pub struct PgClientCache(pub PgPool);

#[async_trait]
impl ClientCache for PgClientCache {
    async fn dcr(&self, issuer: &str, redirect_uri: &str) -> AppResult<Option<String>> {
        sqlx::query_scalar(
            "SELECT client_id FROM oauth_clients WHERE method = 'dcr' AND issuer = $1 AND redirect_uri = $2",
        )
        .bind(issuer)
        .bind(redirect_uri)
        .fetch_optional(&self.0)
        .await
        .map_err(db_err)
    }

    async fn put_dcr(
        &self,
        provider: &str,
        issuer: &str,
        redirect_uri: &str,
        client_id: &str,
    ) -> AppResult<()> {
        let mut tx = self.0.begin().await.map_err(db_err)?;
        sqlx::query("DELETE FROM oauth_clients WHERE method = 'dcr' AND issuer = $1")
            .bind(issuer)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        sqlx::query(
            "INSERT INTO oauth_clients (id, provider, method, issuer, redirect_uri, client_id) VALUES ($1, $2, 'dcr', $3, $4, $5)",
        )
        .bind(tting_os_base::ids::new_id())
        .bind(provider)
        .bind(issuer)
        .bind(redirect_uri)
        .bind(client_id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
        tx.commit().await.map_err(db_err)
    }

    async fn delete_client(&self, client_id: &str) -> AppResult<()> {
        sqlx::query("DELETE FROM oauth_clients WHERE method = 'dcr' AND client_id = $1")
            .bind(client_id)
            .execute(&self.0)
            .await
            .map_err(db_err)
            .map(|_| ())
    }

    async fn my_app(&self, provider: &str) -> AppResult<Option<String>> {
        sqlx::query_scalar(
            "SELECT client_id FROM oauth_clients WHERE method = 'my_app' AND provider = $1",
        )
        .bind(provider)
        .fetch_optional(&self.0)
        .await
        .map_err(db_err)
    }

    async fn set_my_app(&self, provider: &str, client_id: &str) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO oauth_clients (id, provider, method, client_id) VALUES ($1, $2, 'my_app', $3)
             ON CONFLICT (method, provider, issuer, redirect_uri) DO UPDATE SET client_id = EXCLUDED.client_id, created_at = now()",
        )
        .bind(tting_os_base::ids::new_id())
        .bind(provider)
        .bind(client_id)
        .execute(&self.0)
        .await
        .map_err(db_err)
        .map(|_| ())
    }
}
