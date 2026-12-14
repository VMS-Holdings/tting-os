//! vault `note/` 페이지를 전문 검색 색인에 맞춘다. 파일에는 outbox 가 없어 페이지마다 지문을 비교한다.
//! 지문 표는 색인 한 벌(`built_at`)에 묶여, 색인을 다시 만들어 바꿔 끼우면 처음부터 다시 맞춘다.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use tting_os_base::{AppError, AppResult};
use tting_os_runtime::Ctx;
use tting_os_vault::{NoteDoc, note_doc, note_stamps};

use crate::rrf::Bucket;
use crate::set::IndexSet;
use crate::text::Doc;

/// 색인에서 Note 페이지의 `Doc.kind`.
pub const NOTE_KIND: &str = "page";
/// 색인 키 `note:<vault>/<페이지 경로>`.
pub const NOTE_KEY_PREFIX: &str = "note:";

pub fn note_key(vault: &str, path: &str) -> String {
    format!("{NOTE_KEY_PREFIX}{vault}/{path}")
}

/// `note:<vault>/<경로>` → (vault, 경로).
pub fn parse_note_key(key: &str) -> Option<(&str, &str)> {
    key.strip_prefix(NOTE_KEY_PREFIX)?.split_once('/')
}

/// 조상 제목을 본문 앞에 붙여, 상위 페이지 이름으로도 하위 페이지가 걸리게 한다.
fn doc(n: &NoteDoc) -> Doc {
    let at = n
        .updated
        .as_deref()
        .and_then(|u| chrono::DateTime::parse_from_rfc3339(u).ok())
        .map_or(0, |t| t.timestamp_millis());
    Doc {
        id: note_key(&n.vault, &n.path),
        kind: NOTE_KIND.into(),
        bucket: Bucket::Episode,
        title: n.title.clone(),
        body: format!("{}\n{}", n.trail.join(" / "), n.body),
        lang: None,
        at,
    }
}

type Stamps = HashMap<String, String>;

fn stamps(root: &Path, vaults: &[String]) -> Stamps {
    let mut out = Stamps::new();
    for v in vaults {
        for (path, s) in note_stamps(&root.join(v)) {
            out.insert(note_key(v, &path), s);
        }
    }
    out
}

pub(crate) struct NotePages {
    ctx: Arc<Ctx>,
    seen: Mutex<Option<(i64, Stamps)>>,
}

impl NotePages {
    pub(crate) fn new(ctx: Arc<Ctx>) -> Self {
        Self {
            ctx,
            seen: Mutex::new(None),
        }
    }

    /// 바뀐 페이지만 다시 넣고 없어진 페이지를 뺀다. 반영한 페이지 수를 돌려준다.
    pub(crate) async fn sync(&self, set: &IndexSet) -> AppResult<usize> {
        let _turn = set.apply_lock.lock().await;
        let Some(idx) = set.live() else {
            return Ok(0);
        };
        let built = idx.manifest().built_at;
        let vaults: Vec<String> = self.ctx.config().vaults.keys().cloned().collect();
        let root = self.ctx.paths.vault_root();
        let prev = self
            .seen
            .lock()
            .expect("note stamps lock")
            .take()
            .filter(|(b, _)| *b == built)
            .map(|(_, s)| s);
        let (now, n) = tokio::task::spawn_blocking(move || -> AppResult<(Stamps, usize)> {
            let now = stamps(&root, &vaults);
            let gone: Vec<String> = match &prev {
                Some(p) => p
                    .keys()
                    .filter(|k| !now.contains_key(*k))
                    .cloned()
                    .collect(),
                None => idx
                    .text
                    .ids_of_kind(NOTE_KIND)?
                    .into_iter()
                    .filter(|k| !now.contains_key(k))
                    .collect(),
            };
            let changed: Vec<&String> = now
                .iter()
                .filter(|(k, s)| prev.as_ref().and_then(|p| p.get(*k)) != Some(*s))
                .map(|(k, _)| k)
                .collect();
            if gone.is_empty() && changed.is_empty() {
                return Ok((now, 0));
            }
            for k in &gone {
                idx.text.delete(k);
            }
            for k in &changed {
                let Some((vault, path)) = parse_note_key(k) else {
                    continue;
                };
                match note_doc(&root.join(vault), vault, path)? {
                    Some(n) => idx.text.upsert(&doc(&n))?,
                    None => idx.text.delete(k),
                }
            }
            idx.text.commit()?;
            let n = gone.len() + changed.len();
            Ok((now, n))
        })
        .await
        .map_err(AppError::internal)??;
        *self.seen.lock().expect("note stamps lock") = Some((built, now));
        if n > 0 {
            tracing::debug!(pages = n, "note pages indexed");
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_roundtrip() {
        let k = note_key("work", "회의/12월");
        assert_eq!(k, "note:work/회의/12월");
        assert_eq!(parse_note_key(&k), Some(("work", "회의/12월")));
        assert_eq!(parse_note_key("app:items:1"), None);
    }

    #[test]
    fn trail_goes_into_body() {
        let d = doc(&NoteDoc {
            vault: "work".into(),
            path: "a/b".into(),
            title: "B".into(),
            trail: vec!["A".into()],
            body: "본문".into(),
            updated: Some("2026-12-15T09:00:00+09:00".into()),
        });
        assert_eq!(d.id, "note:work/a/b");
        assert_eq!(d.body, "A\n본문");
        assert!(d.at > 0);
    }
}
