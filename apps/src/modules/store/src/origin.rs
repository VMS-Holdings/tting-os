//! 링크 주소가 가리키는 원문의 `(source, source_id)`. 원문 하나를 가리키는 주소가 여럿이라 주소끼리 견주지 않는다.

use rusqlite::Connection;
use tting_task_manager_base::AppResult;
use url::Url;

use crate::items::{Item, by_url_in, find_by_source_in};

/// Slack 글 주소의 시각은 소수점 아래 여섯 자리를 점 없이 붙인다.
const SLACK_MICROS: usize = 6;
const NOTION_ID: usize = 32;

fn origin_of(url: &Url) -> Option<(&'static str, String)> {
    let host = url.host_str()?;
    let on = |domain: &str| {
        host.strip_suffix(domain)
            .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
    };
    let path: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    match path[..] {
        ["archives", channel, message, ..] if on("slack.com") => {
            let ts = message.strip_prefix('p')?;
            let (secs, micros) = ts.split_at_checked(ts.len().checked_sub(SLACK_MICROS)?)?;
            Some(("slack", format!("{channel}:{secs}.{micros}")))
        }
        [_, "issue", key, ..] if on("linear.app") => Some(("linear", key.to_uppercase())),
        [owner, repo, "pull" | "issues", number, ..] if on("github.com") => {
            Some(("github", format!("{owner}/{repo}#{number}")))
        }
        [owner, repo, "commit", sha, ..] if on("github.com") => {
            Some(("github", format!("{owner}/{repo}@{sha}")))
        }
        [.., page] if on("notion.so") || on("notion.site") || on("notion.com") => {
            let opened = url.query_pairs().find(|(k, _)| k == "p");
            let id = opened.map_or(page.to_owned(), |(_, id)| id.into_owned());
            Some(("notion", notion_id(&id)?))
        }
        _ => None,
    }
}

/// `제목-<32자리>` 의 끝 32자리를 API 가 쓰는 8-4-4-4-12 로.
fn notion_id(page: &str) -> Option<String> {
    let hex: String = page.chars().filter(|c| *c != '-').collect();
    let id = hex.get(hex.len().checked_sub(NOTION_ID)?..)?;
    if !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let id = id.to_ascii_lowercase();
    Some(format!(
        "{}-{}-{}-{}-{}",
        &id[..8],
        &id[8..12],
        &id[12..16],
        &id[16..20],
        &id[20..]
    ))
}

/// Linear 이슈 키는 워크스페이스마다 따로 센다.
fn same_workspace(link: &Url, item: &Item) -> bool {
    let workspace = |u: &Url| u.path_segments()?.next().map(str::to_owned);
    item.source != "linear"
        || item
            .url
            .as_deref()
            .and_then(|u| Url::parse(u).ok())
            .is_some_and(|u| workspace(&u) == workspace(link))
}

pub(crate) fn find_in(c: &Connection, url: &str) -> AppResult<Option<Item>> {
    if let Some(exact) = by_url_in(c, url)? {
        return Ok(Some(exact));
    }
    let Ok(mut link) = Url::parse(url) else {
        return Ok(None);
    };
    if let Some((source, id)) = origin_of(&link) {
        return Ok(find_by_source_in(c, source, &id)?.filter(|i| same_workspace(&link, i)));
    }
    link.set_query(None);
    link.set_fragment(None);
    by_url_in(c, link.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(url: &str) -> Option<(&'static str, String)> {
        origin_of(&Url::parse(url).unwrap())
    }

    #[test]
    fn every_way_to_write_a_link_names_the_same_original() {
        let page = "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";
        for (url, source, id) in [
            (
                "https://acme.slack.com/archives/C1/p1765700000000100",
                "slack",
                "C1:1765700000.000100",
            ),
            (
                "https://acme.slack.com/archives/C1/p1765700000000100?thread_ts=1765600000.000200&cid=C1",
                "slack",
                "C1:1765700000.000100",
            ),
            ("https://linear.app/acme/issue/OPS-7", "linear", "OPS-7"),
            (
                "https://linear.app/acme/issue/ops-7/title-of-it#comment-1a2b",
                "linear",
                "OPS-7",
            ),
            ("https://github.com/o/r/pull/12/files", "github", "o/r#12"),
            (
                "https://github.com/o/r/issues/12#issuecomment-1",
                "github",
                "o/r#12",
            ),
            (
                "https://github.com/o/r/commit/abc123",
                "github",
                "o/r@abc123",
            ),
            (
                "https://www.notion.so/acme/Weekly-Sync-0f1e2d3c4b5a69788796a5b4c3d2e1f0?pvs=4",
                "notion",
                page,
            ),
            (
                "https://app.notion.com/p/0f1e2d3c4b5a69788796a5b4c3d2e1f0",
                "notion",
                page,
            ),
            (
                "https://acme.notion.site/0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0",
                "notion",
                page,
            ),
            (
                "https://www.notion.so/acme/11111111111111111111111111111111?v=2&p=0f1e2d3c4b5a69788796a5b4c3d2e1f0&pm=s",
                "notion",
                page,
            ),
        ] {
            assert_eq!(origin(url), Some((source, id.to_owned())), "{url}");
        }
    }

    #[test]
    fn links_to_no_single_original_name_none() {
        for url in [
            "https://github.com/o/r",
            "https://github.com/o/r/pull",
            "https://notgithub.com/o/r/pull/1",
            "https://acme.slack.com/archives/C1",
            "https://acme.slack.com/archives/C1/p123",
            "https://linear.app/acme/project/x",
            "https://www.notion.so/acme/Weekly",
            "https://www.notion.so/회의록-가나다라마바사아자차카타파하가나다라마바사아자차카타파하",
            "https://acme.atlassian.net/browse/OPS-7",
        ] {
            assert_eq!(origin(url), None, "{url}");
        }
    }
}
