//! 플러그인 소개: 목록의 표지와 상세 페이지의 글 · 그림. 묶음과 따로 언어마다 한 꾸러미로 릴리스하고 레지스트리가 주소와 SHA-256 을 적는다.

use base64::Engine;

use super::*;

const MAX_PACK: u64 = 20 * 1024 * 1024;

fn is_image_name(name: &str) -> bool {
    (1..=60).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl PluginService {
    /// 화면 언어의 소개 글과 그림 이름 (`plugins.about`). 소개가 없는 플러그인은 null.
    pub async fn about(&self, id: &str) -> AppResult<Value> {
        let Some(dir) = self.about_dir(id).await? else {
            return Ok(Value::Null);
        };
        let text = std::fs::read(dir.join("about.json")).map_err(AppError::internal)?;
        serde_json::from_slice(&text).map_err(AppError::internal)
    }

    /// 소개 그림 하나 (`plugins.about_image`).
    pub async fn about_image(&self, id: &str, name: &str) -> AppResult<Value> {
        let missing = || AppError::not_found(format!("plugin {id} has no picture {name}"));
        if !is_image_name(name) {
            return Err(missing());
        }
        let dir = self.about_dir(id).await?.ok_or_else(missing)?;
        let bytes = std::fs::read(dir.join(format!("{name}.webp"))).map_err(|_| missing())?;
        let body = base64::engine::general_purpose::STANDARD.encode(bytes);
        Ok(json!({ "url": format!("data:image/webp;base64,{body}") }))
    }

    /// 꾸러미를 푼 폴더. 처음 볼 때 받고, 언어나 소개가 바뀌면 지난 것을 지운다.
    async fn about_dir(&self, id: &str) -> AppResult<Option<PathBuf>> {
        let reg = self.registry(false).await?;
        let Some(packs) = reg
            .plugins
            .iter()
            .find(|p| p.id == id)
            .and_then(|p| p.about.as_ref())
            .map(|a| &a.packs)
        else {
            return Ok(None);
        };
        let Some(asset) = packs.get(&self.lang()).or_else(|| packs.get("en")) else {
            return Ok(None);
        };
        let home = self.ctx.paths.plugins_dir().join(".about").join(id);
        let dir = home.join(asset.sha256.to_ascii_lowercase());
        let lock = {
            let mut all = self.about_locks.lock().expect("about locks");
            all.entry(id.to_string()).or_default().clone()
        };
        let _one = lock.lock().await;
        if dir.join("about.json").is_file() {
            return Ok(Some(dir));
        }
        self.remote.check_url(&self.repo(), &asset.url)?;
        if asset.size > MAX_PACK {
            return Err(AppError::invalid(format!(
                "{id}: introduction is too large"
            )));
        }
        let body = crate::bundle::download(&self.remote.http, id, asset).await?;
        if home.is_dir() {
            std::fs::remove_dir_all(&home).map_err(AppError::internal)?;
        }
        let part = home.join(".part");
        crate::bundle::unpack(id, &body, &part)?;
        std::fs::rename(&part, &dir).map_err(AppError::internal)?;
        Ok(Some(dir))
    }
}
