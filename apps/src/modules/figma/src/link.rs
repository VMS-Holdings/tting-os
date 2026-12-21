//! Figma 링크가 가리키는 파일 · 노드 · 댓글.

use std::sync::LazyLock;

use regex::Regex;
use tting_task_manager_base::{AppError, AppResult};

static PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^/(?:design|file|board|slides|proto|make)/([0-9A-Za-z]{22,128})(?:/branch/([0-9A-Za-z]{22,128}))?(?:/|$)",
    )
    .expect("figma path")
});
static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https://(?:www\.)?figma\.com/[^\s<>|"'()\[\]\\]+"#).expect("figma link")
});

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    /// 가지(branch) 링크면 그 가지의 키
    pub file: String,
    pub node: Option<String>,
    pub comment: Option<String>,
}

impl Place {
    pub fn url(file: &str, node: Option<&str>, comment: Option<&str>) -> String {
        let node = node.map(|n| format!("?node-id={}", n.replace(':', "-").replace(';', "%3B")));
        let comment = comment.map(|c| format!("#{c}"));
        format!(
            "https://www.figma.com/design/{file}{}{}",
            node.unwrap_or_default(),
            comment.unwrap_or_default()
        )
    }
}

/// `https://www.figma.com/design/<키>/<이름>?node-id=1-2#<댓글>`.
pub fn place_of(link: &str) -> Option<Place> {
    let u = url::Url::parse(link.trim()).ok()?;
    let host = u.host_str()?;
    if u.scheme() != "https" || !matches!(host, "figma.com" | "www.figma.com") {
        return None;
    }
    let c = PATH.captures(u.path())?;
    Some(Place {
        file: c.get(2).or(c.get(1))?.as_str().into(),
        node: u
            .query_pairs()
            .find(|(k, _)| k == "node-id")
            .map(|(_, v)| node_id(&v))
            .filter(|n| !n.is_empty()),
        comment: u
            .fragment()
            .filter(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()))
            .map(str::to_string),
    })
}

/// 글에 적힌 링크가 가리키는 파일의 키.
pub fn files_in(text: &str) -> impl Iterator<Item = String> + '_ {
    let links = LINK.find_iter(text);
    links.filter_map(|l| Some(place_of(l.as_str())?.file))
}

/// 링크나 파일 키.
pub fn place(asked: &str) -> AppResult<Place> {
    let asked = asked.trim();
    if is_key(asked) {
        return Ok(Place {
            file: asked.into(),
            ..Default::default()
        });
    }
    place_of(asked).ok_or_else(|| AppError::invalid("file: give a Figma link or a file key"))
}

/// 링크는 `1-2`, API 는 `1:2` 로 적는다.
pub fn node_id(s: &str) -> String {
    s.trim().replace('-', ":")
}

fn is_key(s: &str) -> bool {
    (22..=128).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "AbCdEfGhIjKlMnOpQrStUv";

    #[test]
    fn links() {
        let p = place_of(&format!(
            "https://www.figma.com/design/{KEY}/Home?node-id=82-1073&t=x#1234567"
        ))
        .unwrap();
        assert_eq!(
            (p.file.as_str(), p.node.as_deref(), p.comment.as_deref()),
            (KEY, Some("82:1073"), Some("1234567"))
        );
        let branch = "Zz0123456789Zz0123456789";
        let p = place_of(&format!(
            "https://figma.com/design/{KEY}/branch/{branch}/Home"
        ))
        .unwrap();
        assert_eq!((p.file.as_str(), p.node), (branch, None));
        for bad in [
            KEY.to_string(),
            "https://www.figma.com/files/team/1".into(),
            format!("https://figma.com.evil.example/design/{KEY}/Home"),
            format!("http://www.figma.com/design/{KEY}/Home"),
        ] {
            assert_eq!(place_of(&bad), None, "{bad}");
        }
        let text = format!(
            "<https://www.figma.com/design/{KEY}/Home?node-id=1-2|시안> · [가지](https://figma.com/file/{KEY}/branch/{branch}) \"https://www.figma.com/files/team/1\""
        );
        assert_eq!(files_in(&text).collect::<Vec<_>>(), [KEY, branch]);
        assert!(is_key(KEY) && !is_key("Home"));
        let nested = Place::url(KEY, Some("I1:2;3:4"), None);
        assert_eq!(place_of(&nested).unwrap().node.as_deref(), Some("I1:2;3:4"));
    }
}
