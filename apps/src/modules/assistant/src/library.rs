//! persona 에 넣은 이미지 · 동영상과 만든 캐릭터. `<home>/assistant/` 에 파일로 두고 목록은 `manifest.json` 하나다.
//!
//! 화면은 파일을 조각(base64)으로 보내고 받는다: 크기에 상한이 없고 큰 영상도 메모리에 다 올리지 않는다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult, ids::new_id};

pub(crate) const MOODS: [&str; 5] = ["idle", "called", "listen", "think", "speak"];
const MANIFEST: &str = "manifest.json";
const POSTER: &str = "poster.png";
const SVG_MIME: &str = "image/svg+xml";
const DEFAULT_MIME: &str = "application/octet-stream";
const NAME_CHARS: usize = 200;
/// 화면에 한 번에 돌려주는 조각
const PART: u64 = 3 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Manifest {
    pub sources: Vec<Source>,
    pub character: Option<Character>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Source {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    /// 동영상에서 뽑은 한 장면의 크기. 모델은 동영상 대신 이것을 본다. 없으면 0
    #[serde(default)]
    pub poster: u64,
}

impl Source {
    pub fn is_video(&self) -> bool {
        self.mime.starts_with("video/")
    }
    pub fn is_image(&self) -> bool {
        self.mime.starts_with("image/")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Character {
    pub made_at: DateTime<Utc>,
    pub moods: BTreeMap<String, Look>,
}

/// 한 모습: 그린 그림(`character/<모습>.svg`)이나 사용자의 파일 그대로.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Look {
    Svg,
    Source { source: String },
}

#[derive(Debug, Deserialize)]
pub(crate) struct PutArgs {
    /// 이어 보낼 파일. 없으면 새로 만든다
    pub id: Option<String>,
    pub name: Option<String>,
    pub mime: Option<String>,
    pub offset: u64,
    pub data: String,
    /// 이 조각은 동영상의 한 장면이다
    #[serde(default)]
    pub poster: bool,
}

/// 화면에 보여 줄 파일 하나.
#[derive(Debug, Deserialize)]
pub(crate) struct ReadArgs {
    pub source: Option<String>,
    #[serde(default)]
    pub poster: bool,
    pub mood: Option<String>,
    #[serde(default)]
    pub offset: u64,
}

#[derive(Debug, Serialize)]
pub(crate) struct Part {
    pub data: String,
    pub size: u64,
    pub mime: String,
}

fn source_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join("source").join(id)
}

pub(crate) fn source_file(dir: &Path, s: &Source) -> PathBuf {
    source_dir(dir, &s.id).join(&s.name)
}

pub(crate) fn poster_file(dir: &Path, id: &str) -> PathBuf {
    source_dir(dir, id).join(POSTER)
}

pub(crate) fn mood_file(dir: &Path, mood: &str) -> PathBuf {
    dir.join("character").join(format!("{mood}.svg"))
}

/// 파일 이름 한 칸만 남긴다. 경로 구분자 · 제어 문자 · 앞뒤 점은 쓰지 않는다.
fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let kept: String = last.chars().filter(|c| !c.is_control()).collect();
    let kept = clip(kept.trim().trim_matches('.'), NAME_CHARS);
    if kept.is_empty() { "file".into() } else { kept }
}

fn missing(id: &str) -> AppError {
    AppError::not_found(format!("assistant file {id}"))
}

pub(crate) async fn load(dir: &Path) -> AppResult<Manifest> {
    match tokio::fs::read(dir.join(MANIFEST)).await {
        Ok(b) => serde_json::from_slice(&b).map_err(AppError::internal),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Manifest::default()),
        Err(e) => Err(AppError::internal(e)),
    }
}

/// 임시 파일에 쓰고 바꿔 끼운다: 쓰다 끊겨도 목록이 깨지지 않는다.
pub(crate) async fn save(dir: &Path, m: &Manifest) -> AppResult<()> {
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(AppError::internal)?;
    let tmp = dir.join(format!("{MANIFEST}.tmp"));
    let body = serde_json::to_vec_pretty(m).map_err(AppError::internal)?;
    tokio::fs::write(&tmp, body)
        .await
        .map_err(AppError::internal)?;
    tokio::fs::rename(&tmp, dir.join(MANIFEST))
        .await
        .map_err(AppError::internal)
}

pub(crate) async fn put(dir: &Path, a: PutArgs) -> AppResult<Source> {
    let bytes = STANDARD
        .decode(a.data.as_bytes())
        .map_err(|_| AppError::invalid("bad file data"))?;
    let mut m = load(dir).await?;
    let at = match &a.id {
        Some(id) => m
            .sources
            .iter()
            .position(|s| s.id == *id)
            .ok_or_else(|| missing(id))?,
        None => {
            m.sources.push(Source {
                id: new_id(),
                name: safe_name(a.name.as_deref().unwrap_or_default()),
                mime: a
                    .mime
                    .filter(|x| !x.trim().is_empty())
                    .unwrap_or_else(|| DEFAULT_MIME.into()),
                size: 0,
                poster: 0,
            });
            m.sources.len() - 1
        }
    };
    let s = &mut m.sources[at];
    let (path, have) = if a.poster {
        (poster_file(dir, &s.id), s.poster)
    } else {
        (source_file(dir, s), s.size)
    };
    if a.offset != have {
        return Err(AppError::conflict(format!(
            "file {}: offset {} is not {have}",
            s.id, a.offset
        )));
    }
    if let Some(d) = path.parent() {
        tokio::fs::create_dir_all(d)
            .await
            .map_err(AppError::internal)?;
    }
    let mut out = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await
        .map_err(AppError::internal)?;
    out.write_all(&bytes).await.map_err(AppError::internal)?;
    out.flush().await.map_err(AppError::internal)?;
    let grown = have + bytes.len() as u64;
    if a.poster {
        s.poster = grown;
    } else {
        s.size = grown;
    }
    let row = s.clone();
    save(dir, &m).await?;
    Ok(row)
}

/// 파일을 지운다. 그 파일을 그대로 쓰던 모습은 함께 빠져 「평소」나 기본 캐릭터로 돌아간다.
pub(crate) async fn delete(dir: &Path, id: &str) -> AppResult<()> {
    let mut m = load(dir).await?;
    let before = m.sources.len();
    m.sources.retain(|s| s.id != id);
    if m.sources.len() == before {
        return Err(missing(id));
    }
    if let Some(c) = &mut m.character {
        c.moods
            .retain(|_, l| !matches!(l, Look::Source { source } if source == id));
    }
    save(dir, &m).await?;
    match tokio::fs::remove_dir_all(source_dir(dir, id)).await {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(AppError::internal(e)),
        _ => Ok(()),
    }
}

pub(crate) async fn read(dir: &Path, a: ReadArgs) -> AppResult<Part> {
    let m = load(dir).await?;
    let source = |id: &str| {
        m.sources
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| missing(id))
    };
    let (path, mime) = match (&a.source, &a.mood) {
        (Some(id), _) if a.poster => (poster_file(dir, &source(id)?.id), "image/png".to_string()),
        (Some(id), _) => {
            let s = source(id)?;
            (source_file(dir, s), s.mime.clone())
        }
        (None, Some(mood)) => {
            let look = m.character.as_ref().and_then(|c| c.moods.get(mood));
            match look.ok_or_else(|| missing(mood))? {
                Look::Svg => (mood_file(dir, mood), SVG_MIME.to_string()),
                Look::Source { source: id } => {
                    let s = source(id)?;
                    (source_file(dir, s), s.mime.clone())
                }
            }
        }
        (None, None) => return Err(AppError::invalid("source or mood is required")),
    };
    let mut f = tokio::fs::File::open(&path)
        .await
        .map_err(|_| missing(&path.to_string_lossy()))?;
    let size = f.metadata().await.map_err(AppError::internal)?.len();
    f.seek(std::io::SeekFrom::Start(a.offset))
        .await
        .map_err(AppError::internal)?;
    let mut buf = Vec::new();
    f.take(PART)
        .read_to_end(&mut buf)
        .await
        .map_err(AppError::internal)?;
    Ok(Part {
        data: STANDARD.encode(buf),
        size,
        mime,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: Option<&str>, offset: u64, bytes: &[u8], poster: bool) -> PutArgs {
        PutArgs {
            id: id.map(str::to_string),
            name: Some("../a/캐릭터.png".into()),
            mime: Some("image/png".into()),
            offset,
            data: STANDARD.encode(bytes),
            poster,
        }
    }

    #[tokio::test]
    async fn a_file_arrives_in_parts_and_reads_back() {
        let d = tempfile::tempdir().unwrap();
        let s = put(d.path(), part(None, 0, b"abc", false)).await.unwrap();
        assert_eq!((s.name.as_str(), s.size), ("캐릭터.png", 3));
        assert!(
            put(d.path(), part(Some(&s.id), 0, b"x", false))
                .await
                .is_err()
        );
        let s = put(d.path(), part(Some(&s.id), 3, b"de", false))
            .await
            .unwrap();
        assert_eq!(s.size, 5);
        let s = put(d.path(), part(Some(&s.id), 0, b"PNG", true))
            .await
            .unwrap();
        assert_eq!(s.poster, 3);

        let read_of = |poster| ReadArgs {
            source: Some(s.id.clone()),
            poster,
            mood: None,
            offset: 1,
        };
        let got = read(d.path(), read_of(false)).await.unwrap();
        assert_eq!(
            (STANDARD.decode(got.data).unwrap(), got.size),
            (b"bcde".to_vec(), 5)
        );
        assert_eq!(
            read(d.path(), read_of(true)).await.unwrap().mime,
            "image/png"
        );
    }

    #[tokio::test]
    async fn deleting_a_file_drops_the_moods_that_used_it() {
        let d = tempfile::tempdir().unwrap();
        let s = put(d.path(), part(None, 0, b"abc", false)).await.unwrap();
        let mut m = load(d.path()).await.unwrap();
        m.character = Some(Character {
            made_at: Utc::now(),
            moods: BTreeMap::from([
                ("idle".to_string(), Look::Svg),
                (
                    "speak".to_string(),
                    Look::Source {
                        source: s.id.clone(),
                    },
                ),
            ]),
        });
        save(d.path(), &m).await.unwrap();
        delete(d.path(), &s.id).await.unwrap();
        let m = load(d.path()).await.unwrap();
        assert!(m.sources.is_empty());
        let moods = m.character.unwrap().moods;
        assert_eq!(moods.keys().collect::<Vec<_>>(), ["idle"]);
        assert!(delete(d.path(), &s.id).await.is_err());
    }
}
