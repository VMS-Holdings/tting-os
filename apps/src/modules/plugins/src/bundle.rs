//! 플러그인 묶음: 받기 · SHA-256 확인 · 안전하게 풀기.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use futures::StreamExt;
use sha2::{Digest, Sha256};
use tting_task_manager_base::{AppError, AppResult};

use crate::registry::Asset;
use tting_task_manager_base::vars;

pub const MAX_UNPACKED: u64 = 500 * 1024 * 1024;

/// 받은 바이트. 레지스트리 SHA-256 과 다르면 아무것도 쓰지 않고 거절한다.
pub async fn download(http: &reqwest::Client, id: &str, asset: &Asset) -> AppResult<Vec<u8>> {
    let unavailable = |e: String| {
        AppError::unavailable(format!("download {id}: {e}"))
            .with_key("server.error.plugin_download_failed", vars(&[("id", id)]))
    };
    let res = http
        .get(&asset.url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| unavailable(e.to_string()))?;
    let limit = asset.size.min(MAX_UNPACKED);
    let mut body = Vec::with_capacity(limit as usize);
    let mut stream = res.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| unavailable(e.to_string()))?;
        if (body.len() + chunk.len()) as u64 > limit {
            return Err(hash_mismatch(id));
        }
        body.extend_from_slice(&chunk);
    }
    check_hash(id, &body, &asset.sha256)?;
    Ok(body)
}

pub fn check_hash(id: &str, body: &[u8], expected: &str) -> AppResult<()> {
    let got = hex::encode(Sha256::digest(body));
    if got.eq_ignore_ascii_case(expected.trim()) {
        Ok(())
    } else {
        Err(hash_mismatch(id))
    }
}

fn hash_mismatch(id: &str) -> AppError {
    AppError::forbidden(format!("{id}: bundle SHA-256 does not match the registry"))
        .with_key("server.error.plugin_hash_mismatch", vars(&[("id", id)]))
}

fn invalid(id: &str, why: impl std::fmt::Display) -> AppError {
    let why = why.to_string();
    AppError::invalid(format!("{id}: bad bundle: {why}")).with_key(
        "server.error.plugin_bundle_invalid",
        vars(&[("id", id), ("reason", &why)]),
    )
}

/// `./a/b` · `a/b` → 안전한 상대 경로. 절대 경로 · `..` 는 None.
fn clean(p: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::Normal(s) => out.push(s),
            _ => return None,
        }
    }
    Some(out)
}

/// tar.gz 를 `dest`(없어야 한다)에 푼다. 링크 · 장치 파일 · 경로 탈출 · 500MB 초과를 거절한다.
pub fn unpack(id: &str, body: &[u8], dest: &Path) -> AppResult<()> {
    std::fs::create_dir_all(dest).map_err(AppError::internal)?;
    let r = unpack_into(id, body, dest);
    if r.is_err() {
        let _ = std::fs::remove_dir_all(dest);
    }
    r
}

fn unpack_into(id: &str, body: &[u8], dest: &Path) -> AppResult<()> {
    let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(body));
    let mut total: u64 = 0;
    for entry in ar.entries().map_err(|e| invalid(id, e))? {
        let mut entry = entry.map_err(|e| invalid(id, e))?;
        let path = entry.path().map_err(|e| invalid(id, e))?.into_owned();
        let rel = clean(&path).ok_or_else(|| invalid(id, format!("path {}", path.display())))?;
        let kind = entry.header().entry_type();
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dest.join(&rel);
        if kind.is_dir() {
            std::fs::create_dir_all(&target).map_err(AppError::internal)?;
        } else if kind.is_file() {
            total += entry.header().size().map_err(|e| invalid(id, e))?;
            if total > MAX_UNPACKED {
                return Err(invalid(id, "larger than 500MB"));
            }
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(AppError::internal)?;
            }
            let mode = entry.header().mode().unwrap_or(0o644);
            let mut buf = Vec::new();
            (&mut entry)
                .take(MAX_UNPACKED)
                .read_to_end(&mut buf)
                .map_err(|e| invalid(id, e))?;
            std::fs::write(&target, &buf).map_err(AppError::internal)?;
            if mode & 0o111 != 0 {
                tting_task_manager_platform::set_executable(&target).map_err(AppError::internal)?;
            }
        } else {
            return Err(invalid(
                id,
                format!("{} is not a file or folder", rel.display()),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tgz(entries: &[(&str, tar::EntryType, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        for (name, kind, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(*kind);
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            if *kind == tar::EntryType::Symlink {
                h.set_link_name("/etc/passwd").unwrap();
            }
            // set_path 가 `..` 를 막으므로 이름 칸에 직접 쓴다 (악성 묶음 재현).
            let bytes = name.as_bytes();
            h.as_old_mut().name[..bytes.len()].copy_from_slice(bytes);
            h.set_cksum();
            b.append(&h, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn unpacks_dot_prefixed_bundle() {
        let d = tempfile::tempdir().unwrap();
        let body = tgz(&[
            ("./", tar::EntryType::Directory, b""),
            ("./bin/", tar::EntryType::Directory, b""),
            ("./bin/hello", tar::EntryType::Regular, b"#!"),
            ("./plugin.json", tar::EntryType::Regular, b"{}"),
        ]);
        let dest = d.path().join("x");
        unpack("hello", &body, &dest).unwrap();
        assert!(dest.join("bin/hello").is_file() && dest.join("plugin.json").is_file());
    }

    #[test]
    fn rejects_escape_and_links() {
        let d = tempfile::tempdir().unwrap();
        for bad in [
            tgz(&[("../evil", tar::EntryType::Regular, b"x")]),
            tgz(&[("/abs", tar::EntryType::Regular, b"x")]),
            tgz(&[("./link", tar::EntryType::Symlink, b"")]),
            tgz(&[("./dev", tar::EntryType::Char, b"")]),
        ] {
            let dest = d.path().join("y");
            let e = unpack("hello", &bad, &dest).unwrap_err();
            assert_eq!(e.key(), Some("server.error.plugin_bundle_invalid"));
            assert!(!dest.exists(), "실패하면 아무것도 남지 않는다");
            assert!(!d.path().join("evil").exists());
        }
    }

    #[test]
    fn hash_must_match() {
        assert!(
            check_hash(
                "h",
                b"abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            )
            .is_ok()
        );
        let e = check_hash(
            "h",
            b"abd",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        )
        .unwrap_err();
        assert_eq!(e.key(), Some("server.error.plugin_hash_mismatch"));
    }
}
