//! 플러그인 스킬 3단 우선순위 + 사용자 수정을 지키는 업그레이드.
//! ① config `<section>.skills.<name>` → ② `~/.tting/skills/plugins/<id>/<name>/` 사본 → ③ 번들 `skills/<name>/`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tting_task_manager_base::hash::sha256_hex;

const HASHES: &str = ".tting-hashes";

fn files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_path_buf());
            }
        }
    }
    out.sort();
    out
}

fn read_hashes(user_root: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(user_root.join(HASHES))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// 번들 원본을 사용자 사본으로 맞춘다. 사용자가 고치지 않은 사본만 새 원본으로 덮는다. (갱신한 파일 수)
pub fn sync_copies(bundle_skills: &Path, user_root: &Path) -> std::io::Result<usize> {
    if !bundle_skills.is_dir() {
        return Ok(0);
    }
    std::fs::create_dir_all(user_root)?;
    let mut hashes = read_hashes(user_root);
    let mut n = 0;
    for rel in files(bundle_skills) {
        let key = rel.to_string_lossy().replace('\\', "/");
        let src = std::fs::read(bundle_skills.join(&rel))?;
        let src_hash = sha256_hex(&src);
        let dst = user_root.join(&rel);
        let write = match std::fs::read(&dst) {
            Err(_) => true,
            Ok(cur) => {
                let cur_hash = sha256_hex(&cur);
                // 사본이 지난 원본 그대로면 (=사용자 미수정) 새 원본으로
                cur_hash != src_hash && hashes.get(&key) == Some(&cur_hash)
            }
        };
        if write {
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::write(&dst, &src)?;
            hashes.insert(key, src_hash);
            n += 1;
        } else if std::fs::read(&dst)
            .map(|c| sha256_hex(c) == src_hash)
            .unwrap_or(false)
        {
            hashes.insert(key, src_hash);
        }
    }
    std::fs::write(
        user_root.join(HASHES),
        serde_json::to_string_pretty(&hashes).unwrap_or_default(),
    )?;
    Ok(n)
}

fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => dirs::home_dir().unwrap_or_default().join(rest),
        None => PathBuf::from(p),
    }
}

/// 스킬 이름 → 해석된 폴더.
pub fn resolve(
    bundle_skills: &Path,
    user_root: &Path,
    overrides: &BTreeMap<String, String>,
) -> BTreeMap<String, PathBuf> {
    let mut out = BTreeMap::new();
    let Ok(rd) = std::fs::read_dir(bundle_skills) else {
        return out;
    };
    for e in rd.flatten() {
        if !e.path().is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        let chosen = overrides
            .get(&name)
            .map(|p| expand(p))
            .filter(|p| p.is_absolute() && p.is_dir())
            .or_else(|| Some(user_root.join(&name)).filter(|p| p.is_dir()))
            .unwrap_or_else(|| e.path());
        out.insert(name, chosen);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_keeps_user_edits() {
        let t = tempfile::tempdir().unwrap();
        let v1 = t.path().join("v1/skills");
        let v2 = t.path().join("v2/skills");
        let user = t.path().join("user");
        for (d, a, b) in [(&v1, "A1", "B1"), (&v2, "A2", "B2")] {
            std::fs::create_dir_all(d.join("s")).unwrap();
            std::fs::write(d.join("s/a.md"), a).unwrap();
            std::fs::write(d.join("s/b.md"), b).unwrap();
        }
        assert_eq!(sync_copies(&v1, &user).unwrap(), 2);
        std::fs::write(user.join("s/b.md"), "사용자 수정").unwrap();
        assert_eq!(sync_copies(&v2, &user).unwrap(), 1);
        assert_eq!(std::fs::read_to_string(user.join("s/a.md")).unwrap(), "A2");
        assert_eq!(
            std::fs::read_to_string(user.join("s/b.md")).unwrap(),
            "사용자 수정"
        );
        // 해석: 사본 > 번들, config 지정 > 사본
        let r = resolve(&v2, &user, &BTreeMap::new());
        assert_eq!(r["s"], user.join("s"));
        let o = t.path().join("mine");
        std::fs::create_dir_all(&o).unwrap();
        let r = resolve(
            &v2,
            &user,
            &BTreeMap::from([("s".to_string(), o.to_string_lossy().to_string())]),
        );
        assert_eq!(r["s"], o);
        let r = resolve(&v2, &t.path().join("none"), &BTreeMap::new());
        assert_eq!(r["s"], v2.join("s"));
    }
}
