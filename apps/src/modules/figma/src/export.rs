//! 노드를 그림 파일로. Figma 가 그린 그림의 주소를 받아 캐시 폴더에 내려받는다. 파일이 그대로면 받은 것을 다시 쓴다.
//! <https://developers.figma.com/docs/rest-api/file-endpoints/#get-image-endpoint>

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};

use crate::api::{Api, touched};

pub(crate) const FORMATS: [&str; 4] = ["png", "jpg", "svg", "pdf"];
const KEEP: Duration = Duration::from_secs(14 * 24 * 60 * 60);

pub(crate) struct Ask<'a> {
    pub file: &'a str,
    pub nodes: &'a [String],
    /// [`FORMATS`]
    pub format: &'a str,
    pub scale: i64,
}

fn file_name(node: &str, a: &Ask<'_>) -> String {
    let id: String = node
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    match a.format {
        "png" | "jpg" => format!("{id}@{}x.{}", a.scale, a.format),
        f => format!("{id}.{f}"),
    }
}

/// 오래된 그림을 지운다.
fn prune(root: &Path) {
    let old = |p: &Path| {
        let at = p.metadata().and_then(|m| m.modified()).ok();
        at.and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age > KEEP)
    };
    for d in std::fs::read_dir(root).into_iter().flatten().flatten() {
        if old(&d.path())
            && let Err(e) = std::fs::remove_dir_all(d.path())
        {
            tracing::debug!(error = %e, "old figma images");
        }
    }
}

/// 노드마다 `{node, path}` 또는 `{node, error}`.
pub(crate) async fn export(api: &Api<'_>, cache: &Path, a: Ask<'_>) -> AppResult<Vec<Value>> {
    let root = cache.join("figma");
    prune(&root);
    let meta = api.meta(a.file).await?;
    let at = touched(&meta).unwrap_or_else(tting_task_manager_base::ids::new_id);
    let dir = root.join(format!("{}-{at}", a.file));
    std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
    let path = |n: &str| -> PathBuf { dir.join(file_name(n, &a)) };
    let left: Vec<&str> = a
        .nodes
        .iter()
        .map(String::as_str)
        .filter(|n| !path(n).exists())
        .collect();
    let mut urls = Value::Null;
    if !left.is_empty() {
        let mut p = vec![("ids", left.join(",")), ("format", a.format.to_string())];
        if matches!(a.format, "png" | "jpg") {
            p.push(("scale", a.scale.to_string()));
        }
        urls = api.get(&format!("/images/{}", a.file), &p).await?["images"].take();
    }
    let mut out = Vec::new();
    for n in a.nodes {
        let to = path(n);
        if left.contains(&n.as_str()) {
            let Some(url) = urls[n].as_str().filter(|u| u.starts_with("https://")) else {
                let why =
                    "Figma has no picture for this node: no such id, or nothing visible in it";
                out.push(json!({"node": n, "error": why}));
                continue;
            };
            let bytes = api.http.bytes(url).await?;
            std::fs::write(&to, bytes).map_err(AppError::internal)?;
        }
        out.push(json!({"node": n, "path": to}));
    }
    Ok(out)
}
