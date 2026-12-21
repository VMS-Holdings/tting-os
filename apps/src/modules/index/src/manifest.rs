//! `index/manifest.json`: 색인을 만든 빌드(엔진 · 사전 · 분석기 · 임베딩 모델)와 원본별 처리한 outbox 마지막 번호.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tting_task_manager_base::{AppError, AppResult};

use crate::EMBED_DIM;

/// 색인 파일 모양(필드 · 표)을 바꾸면 올린다.
const SCHEMA: u32 = 2;
/// 의존성을 올리면 같이 고친다(`Cargo.lock` 과 맞는지 시험이 본다).
pub(crate) const TANTIVY: &str = "0.27.0";
pub(crate) const LINDERA: &str = "7.4.2";
pub(crate) const USEARCH: &str = "2.26.6";
const DICTIONARIES: [&str; 3] = ["ko-dic", "ipadic", "jieba"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub schema: u32,
    pub tantivy: String,
    pub lindera: String,
    pub dictionaries: Vec<String>,
    pub analyzers: String,
    pub usearch: String,
    pub vector: String,
    pub embedding_model: Option<String>,
}

impl Build {
    pub fn current(embedding_model: Option<&str>) -> Self {
        Self {
            schema: SCHEMA,
            tantivy: TANTIVY.into(),
            lindera: LINDERA.into(),
            dictionaries: DICTIONARIES
                .iter()
                .map(|d| format!("{d}@{LINDERA}"))
                .collect(),
            analyzers: crate::analyzers::ANALYZERS.into(),
            usearch: USEARCH.into(),
            vector: format!("f16x{EMBED_DIM}/cos"),
            embedding_model: embedding_model.map(str::to_string),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub build: Build,
    /// 원본 이름(`app` · `memory`) → 색인에 반영한 outbox 마지막 번호.
    #[serde(default)]
    pub outbox: BTreeMap<String, i64>,
    /// UTC 밀리초.
    pub built_at: i64,
}

impl Manifest {
    pub fn new(build: Build) -> Self {
        Self {
            build,
            outbox: BTreeMap::new(),
            built_at: chrono::Utc::now().timestamp_millis(),
        }
    }

    pub fn read(path: &Path) -> AppResult<Option<Self>> {
        match std::fs::read(path) {
            Ok(raw) => serde_json::from_slice(&raw)
                .map(Some)
                .map_err(AppError::internal),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(AppError::internal(e)),
        }
    }

    /// 임시 파일에 쓰고 이름을 바꿔, 중간에 끊겨도 반쯤 쓴 파일이 남지 않게 한다.
    pub fn write(&self, path: &Path) -> AppResult<()> {
        let tmp = path.with_extension("json.tmp");
        let raw = serde_json::to_vec_pretty(self).map_err(AppError::internal)?;
        std::fs::write(&tmp, raw).map_err(AppError::internal)?;
        std::fs::rename(&tmp, path).map_err(AppError::internal)
    }

    pub fn cursor(&self, source: &str) -> i64 {
        self.outbox.get(source).copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locked(name: &str) -> String {
        let lock = include_str!("../../../../Cargo.lock");
        let at = lock
            .find(&format!("name = \"{name}\"\nversion = \""))
            .unwrap_or_else(|| panic!("{name} not in Cargo.lock"));
        let rest = &lock[at..];
        let v = rest.split('"').nth(3).unwrap_or_default();
        v.to_string()
    }

    #[test]
    fn engine_versions_match_cargo_lock() {
        assert_eq!(locked("tantivy"), TANTIVY);
        assert_eq!(locked("lindera"), LINDERA);
        assert_eq!(locked("usearch"), USEARCH);
    }

    #[test]
    fn roundtrip_and_build_compare() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("manifest.json");
        assert!(Manifest::read(&p).unwrap().is_none());
        let mut m = Manifest::new(Build::current(Some("m1")));
        m.outbox.insert("app".into(), 7);
        m.write(&p).unwrap();
        let back = Manifest::read(&p).unwrap().unwrap();
        assert_eq!(back, m);
        assert_eq!(back.cursor("app"), 7);
        assert_eq!(back.cursor("memory"), 0);
        assert_ne!(back.build, Build::current(Some("m2")));
    }
}
