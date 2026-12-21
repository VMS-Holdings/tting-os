//! Notion 의 알림 메일. 자동 메일이지만 사람이 한 일을 알리는 것이라 사람이 보낸 메일과 같이 다룬다
//! (알림함을 읽는 API 가 없다). 모아 둔 메일에도 바로 듣게 저장할 때가 아니라 읽을 때 가린다.

use crate::items::Item;

/// 알림을 보내는 주소. 두 도메인을 섞어 쓴다. 홍보 메일은 `team@` 에서 온다.
const SENDERS: [&str; 2] = ["notify@mail.notion.com", "notify@mail.notion.so"];

/// `items` 조건: 자동 메일은 빼고 Notion 의 알림은 남긴다. 추천 문서 · 인기 문서 메일은 알림이 아니다.
pub(crate) const FROM_PEOPLE: &str = "CASE
    WHEN COALESCE(json_extract(meta, '$.from.email'), '') IN ('notify@mail.notion.com', 'notify@mail.notion.so')
    THEN COALESCE(title, '') NOT LIKE 'For you in %' AND COALESCE(title, '') NOT LIKE 'Trending in %'
    ELSE COALESCE(json_extract(meta, '$.automated'), 0) = 0 END";

pub fn is_notion(item: &Item) -> bool {
    let from = item.meta.pointer("/from/email").and_then(|v| v.as_str());
    from.is_some_and(|e| SENDERS.contains(&e))
}

/// 여러 변경을 모은 메일. 나를 부른 것이 아니다.
pub fn is_digest(item: &Item) -> bool {
    let title = item.title.as_deref().unwrap_or_default();
    is_notion(item) && title.contains(" made updates in ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_knows_the_same_senders() {
        assert!(SENDERS.iter().all(|s| FROM_PEOPLE.contains(s)));
    }
}
