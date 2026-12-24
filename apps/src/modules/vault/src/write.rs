//! OKF 개념 파일 쓰기 — 확정 지식 기록 (지식 쓰기는 로컬 전용 vault 에서도 된다).

use std::collections::HashSet;
use std::path::Path;

use serde_yaml::Mapping;
use tting_task_manager_base::{AppError, AppResult};

use crate::{fm, okf};

pub struct NewConcept<'a> {
    pub vault: &'a str,
    /// `knowledge` | `user`
    pub bundle: &'a str,
    /// 번들 안 폴더 (topic 또는 사람 handle). 비우면 번들 루트.
    pub dir: &'a str,
    pub slug: &'a str,
    pub frontmatter: Mapping,
    pub body: &'a str,
    /// log.md 에 남길 날짜 (YYYY-MM-DD, KST).
    pub date: &'a str,
}

/// 파일 이름에 쓸 slug. 영숫자·한글만 남기고 `-` 로 잇는다.
pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            for l in ch.to_lowercase() {
                out.push(l);
            }
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
        if out.chars().count() >= 48 {
            break;
        }
    }
    out.trim_matches('-').to_string()
}

/// 개념 파일을 만들고 log.md · index.md 를 갱신한다. vault 기준 경로를 돌려준다.
pub fn write_concept(vault_root: &Path, c: &NewConcept) -> AppResult<String> {
    let vdir = vault_root.join(c.vault);
    let dir_rel = if c.dir.is_empty() {
        c.bundle.to_string()
    } else {
        format!("{}/{}", c.bundle, c.dir.trim_matches('/'))
    };
    if dir_rel.split('/').any(|s| s == ".." || s.starts_with('.')) {
        return Err(AppError::invalid(format!("invalid folder: {dir_rel}")));
    }
    let base = if c.slug.is_empty() { "note" } else { c.slug };
    // `id` 는 번들 안에서 하나뿐이어야 한다(OKF `duplicate_id`). 다른 폴더의 같은 이름도 피한다.
    let taken: HashSet<String> = okf::bundle_md_files(&vdir, c.bundle)
        .iter()
        .filter_map(|f| Path::new(f).file_stem()?.to_str().map(str::to_string))
        .collect();
    let mut slug = base.to_string();
    let mut n = 2;
    while taken.contains(&slug) {
        slug = format!("{base}-{n}");
        n += 1;
    }
    let mut frontmatter = c.frontmatter.clone();
    let id = serde_yaml::Value::String("id".into());
    if frontmatter.contains_key(&id) {
        frontmatter.insert(id, serde_yaml::Value::String(slug.clone()));
    }
    let rel = format!("{dir_rel}/{slug}.md");
    let path = vdir.join(&rel);
    std::fs::create_dir_all(vdir.join(&dir_rel)).map_err(AppError::internal)?;
    std::fs::write(&path, fm::render(&frontmatter, c.body)).map_err(AppError::internal)?;
    let title = fm::get_str(&frontmatter, "title").unwrap_or_else(|| slug.clone());
    let link = rel.strip_prefix(&format!("{}/", c.bundle)).unwrap_or(&rel);
    okf::append_log(
        &vdir.join(c.bundle).join("log.md"),
        c.date,
        &format!("- 추가 [{}](./{link})", title.replace(['[', ']'], "")),
    )
    .map_err(AppError::internal)?;
    okf::write_indexes(&vdir, c.bundle).map_err(AppError::internal)?;
    Ok(rel)
}

/// 있는 개념 파일의 머리말과 본문을 바꿔 쓰고 목차를 다시 만든다. `log` 가 있으면 log.md 에 한 줄 남긴다.
pub fn rewrite_concept(
    vault_root: &Path,
    path_in_root: &str,
    frontmatter: &Mapping,
    body: &str,
    log: Option<(&str, &str)>,
) -> AppResult<()> {
    let mut parts = path_in_root.splitn(3, '/');
    let (Some(vault), Some(bundle), Some(inner)) = (parts.next(), parts.next(), parts.next())
    else {
        return Err(AppError::invalid(format!("invalid path: {path_in_root}")));
    };
    let p = vault_root.join(path_in_root);
    if !p.is_file() {
        return Err(AppError::not_found(path_in_root.to_string()));
    }
    std::fs::write(&p, fm::render(frontmatter, body)).map_err(AppError::internal)?;
    let vdir = vault_root.join(vault);
    if let Some((date, verb)) = log {
        let title = fm::get_str(frontmatter, "title").unwrap_or_else(|| inner.to_string());
        okf::append_log(
            &vdir.join(bundle).join("log.md"),
            date,
            &format!("- {verb} [{}](./{inner})", title.replace(['[', ']'], "")),
        )
        .map_err(AppError::internal)?;
    }
    okf::write_indexes(&vdir, bundle).map_err(AppError::internal)?;
    Ok(())
}

/// 대체된 Statement 를 지난 것으로 내린다: 머리말의 `status` · `rank` 줄만 바꾸고 나머지 글자(본문 · 근거)는 그대로 둔다.
pub fn deprecate(vault_root: &Path, path_in_root: &str) -> AppResult<()> {
    let p = vault_root.join(path_in_root);
    let text = std::fs::read_to_string(&p)
        .map_err(|e| AppError::not_found(format!("{path_in_root}: {e}")))?;
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let close = lines
        .iter()
        .skip(1)
        .position(|l| l.trim_end() == "---")
        .map(|i| i + 1)
        .filter(|_| lines.first().is_some_and(|l| l.trim_end() == "---"))
        .ok_or_else(|| AppError::invalid(format!("{path_in_root}: no front matter")))?;
    let mut end = close;
    for key in ["status", "rank"] {
        let line = format!("{key}: deprecated\n");
        match lines[1..end]
            .iter()
            .position(|l| l.starts_with(&format!("{key}:")))
        {
            Some(i) => lines[i + 1] = line,
            None => {
                lines.insert(end, line);
                end += 1;
            }
        }
    }
    std::fs::write(&p, lines.concat()).map_err(AppError::internal)?;
    let mut parts = path_in_root.splitn(3, '/');
    if let (Some(v), Some(b)) = (parts.next(), parts.next()) {
        okf::write_indexes(&vault_root.join(v), b).map_err(AppError::internal)?;
    }
    Ok(())
}

/// 다시 써도 보존하는 머리말 키 (시간 롤업이 단 표시).
const KEEP_KEYS: [&str; 2] = ["index_tier", "rolled_up_into"];

/// 생성 문서 쓰기 (vault 기준 `rel`). 내용이 같으면 건드리지 않는다. 반환: (새로 만듦, 바뀜).
pub fn upsert_doc(
    vault_root: &Path,
    vault: &str,
    rel: &str,
    frontmatter: &Mapping,
    body: &str,
) -> AppResult<(bool, bool)> {
    if rel
        .split('/')
        .any(|s| s == ".." || s.is_empty() || s.starts_with('.'))
    {
        return Err(AppError::invalid(format!("invalid path: {rel}")));
    }
    let p = vault_root.join(vault).join(rel);
    let old = std::fs::read_to_string(&p).ok();
    // 롤업 표시(색인 계층 · 묶인 곳)는 다시 써도 남긴다
    let mut front = frontmatter.clone();
    if let Some(prev) = old.as_deref().and_then(|t| fm::split(t).0.map().cloned()) {
        for k in KEEP_KEYS {
            let key = serde_yaml::Value::String(k.into());
            if !front.contains_key(&key)
                && let Some(v) = prev.get(&key)
            {
                front.insert(key, v.clone());
            }
        }
    }
    let text = fm::render(&front, body);
    if old.as_deref() == Some(text.as_str()) {
        return Ok((false, false));
    }
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(AppError::internal)?;
    }
    std::fs::write(&p, text).map_err(AppError::internal)?;
    Ok((old.is_none(), true))
}

/// JSON 머리말로 [`upsert_doc`]. 반환: 바뀌었는지.
pub fn upsert_json(
    vault_root: &Path,
    vault: &str,
    rel: &str,
    front: &serde_json::Value,
    body: &str,
) -> AppResult<bool> {
    Ok(upsert_doc(vault_root, vault, rel, &fm::from_json(front), body)?.1)
}

/// 머리말만 고친다 (반박/대체 시 `status: deprecated` 등). 본문은 그대로.
pub fn update_frontmatter(
    vault_root: &Path,
    path_in_root: &str,
    f: impl FnOnce(&mut Mapping),
) -> AppResult<()> {
    edit_frontmatter(vault_root, path_in_root, f)?;
    // 목차 재생성 (status 가 목차 줄에 나온다)
    let mut parts = path_in_root.splitn(3, '/');
    if let (Some(v), Some(b)) = (parts.next(), parts.next()) {
        okf::write_indexes(&vault_root.join(v), b).map_err(AppError::internal)?;
    }
    Ok(())
}

/// [`update_frontmatter`] 에서 목차를 뺀 것. 여러 문서를 고치는 쪽이 끝에 한 번 다시 만든다.
pub fn edit_frontmatter(
    vault_root: &Path,
    path_in_root: &str,
    f: impl FnOnce(&mut Mapping),
) -> AppResult<()> {
    let p = vault_root.join(path_in_root);
    let text = std::fs::read_to_string(&p)
        .map_err(|e| AppError::not_found(format!("{path_in_root}: {e}")))?;
    let (front, body) = fm::split(&text);
    let mut m = front
        .map()
        .cloned()
        .ok_or_else(|| AppError::invalid(format!("{path_in_root}: no front matter")))?;
    f(&mut m);
    std::fs::write(&p, fm::render(&m, body)).map_err(AppError::internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deprecating_touches_only_the_status_lines() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("work/knowledge/ops");
        std::fs::create_dir_all(&dir).unwrap();
        let before = "---\ntype: rule\ntitle: \"금요일 배포 금지\"\nstatus: stable\ntime:\n  phenomenon_at: \"2026-10-01T09:00:00+09:00\"\nsources:\n- resource: https://example.com/a\n  quote: '금요일: 금지'\n---\n\n금요일 오후에는 배포하지 않는다.\n";
        std::fs::write(dir.join("rule.md"), before).unwrap();
        deprecate(d.path(), "work/knowledge/ops/rule.md").unwrap();
        let after = std::fs::read_to_string(dir.join("rule.md")).unwrap();
        assert_eq!(
            after,
            before
                .replace("status: stable\n", "status: deprecated\n")
                .replace("---\n\n금요일", "rank: deprecated\n---\n\n금요일"),
            "상태 두 줄 말고는 한 글자도 바뀌지 않는다"
        );
        deprecate(d.path(), "work/knowledge/ops/rule.md").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("rule.md")).unwrap(), after);
    }

    #[test]
    fn slug() {
        assert_eq!(
            slugify("⌘K Search에서 개인 vault 제외!"),
            "k-search에서-개인-vault-제외"
        );
        assert_eq!(slugify("  "), "");
    }

    #[test]
    fn empty_slug_collision_keeps_note_prefix() {
        let d = tempfile::tempdir().unwrap();
        let c = NewConcept {
            vault: "work",
            bundle: "knowledge",
            dir: "",
            slug: "",
            frontmatter: Mapping::new(),
            body: "x",
            date: "2026-12-14",
        };
        assert_eq!(write_concept(d.path(), &c).unwrap(), "knowledge/note.md");
        assert_eq!(write_concept(d.path(), &c).unwrap(), "knowledge/note-2.md");
    }

    #[test]
    fn same_slug_in_another_folder_gets_its_own_id() {
        let d = tempfile::tempdir().unwrap();
        let mut frontmatter = Mapping::new();
        frontmatter.insert("id".into(), "rule-deploy".into());
        let write = |dir: &str| {
            let c = NewConcept {
                vault: "work",
                bundle: "knowledge",
                dir,
                slug: "rule-deploy",
                frontmatter: frontmatter.clone(),
                body: "x",
                date: "2026-12-22",
            };
            write_concept(d.path(), &c).unwrap()
        };
        assert_eq!(write("ops"), "knowledge/ops/rule-deploy.md");
        let second = write("infra");
        assert_eq!(second, "knowledge/infra/rule-deploy-2.md");
        let text = std::fs::read_to_string(d.path().join("work").join(second)).unwrap();
        assert!(text.contains("id: rule-deploy-2"), "{text}");
    }
}
