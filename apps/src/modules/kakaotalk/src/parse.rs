//! 카카오톡 화면 트리 → 방 · 글. 언어에 매이지 않게 이름표 대신 자리와 모양으로 읽는다.
//! 26.5(영어) 실물과 26.9 · 26.10(한국어) 모양을 함께 받는다.

use chrono::{DateTime, Local, Utc};
use tting_task_manager_platform::ax::Node;

use crate::{Message, Room, RoomKind, when};

pub const MAIN_WINDOW: &str = "Main Window";
pub const CHATS_TAB: &str = "chatrooms";
/// 방 줄 메뉴의 「채팅방 열기」. 같은 메뉴에 「나가기」가 있어 글이 정확히 같은 것만 누른다.
pub const OPEN_ROOM: [&str; 5] = [
    "Enter chatroom",
    "채팅방 열기",
    "トークルームに入る",
    "Open chat",
    "Open Chat",
];
const MEMBERS: &str = "Count Label";
/// 접근성 이름에 방 종류를 앞에 붙이는 판이 있다 (26.10).
const PREFIXES: [(&str, RoomKind); 2] = [
    ("나와의 채팅, ", RoomKind::Me),
    ("오픈채팅, ", RoomKind::Open),
];
/// 같은 줄에 있다고 볼 세로 차이.
const SAME_LINE: f64 = 8.0;
/// 사진으로 볼 그림의 한 변. 아이콘 · 이모지는 이보다 작다.
const PHOTO_MIN: f64 = 60.0;

/// 프로필 사진이 있는 자리. 공유 단추는 이보다 오른쪽이다.
const PROFILE_X: f64 = 30.0;

const IMAGE: &str = "[image]";
const FILE: &str = "[file]";

fn text(n: &Node) -> Option<&str> {
    n.value.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

fn count(s: &str) -> Option<(u32, bool)> {
    let more = s.ends_with('+');
    let n = s.trim_end_matches('+').replace(',', "").parse().ok()?;
    Some((n, more))
}

/// 방 목록의 한 줄. 친구 탭의 줄처럼 방이 아니면 `None`.
pub fn room(row: &Node, now: DateTime<Local>) -> Option<Room> {
    let texts: Vec<&Node> = row.walk().filter(|n| n.role == "AXStaticText").collect();
    let first = texts.first()?;
    let name = text(first)?;
    let preview = row.find("AXTextArea")?;
    let badges: Vec<&str> = row
        .walk()
        .filter(|n| n.role == "AXImage")
        .filter_map(|n| n.desc.as_deref())
        .collect();
    let badge = |s: &str| badges.iter().any(|b| b.contains(s));
    let (name, prefixed) = PREFIXES
        .iter()
        .find_map(|(p, k)| Some((name.strip_prefix(p)?, Some(*k))))
        .unwrap_or((name, None));
    let at = texts[1..].iter().find_map(|n| when::listed(text(n)?, now));
    let same_line = |n: &Node| (n.y - first.y).abs() <= SAME_LINE;
    let members = texts[1..]
        .iter()
        .find(|n| n.id.as_deref() == Some(MEMBERS) || same_line(n) && count_of(n).is_some())
        .and_then(|n| count_of(n))
        .map(|(n, _)| n);
    let unread = texts[1..]
        .iter()
        .filter(|n| n.id.as_deref() != Some(MEMBERS) && !same_line(n))
        .find_map(|n| count_of(n));
    let kind = prefixed.unwrap_or(match () {
        _ if badge("badge me") => RoomKind::Me,
        _ if badge("openchat") => RoomKind::Open,
        _ if members.is_some() => RoomKind::Group,
        _ => RoomKind::Direct,
    });
    Some(Room {
        name: name.to_string(),
        kind,
        members,
        unread: unread.map_or(0, |(n, _)| n),
        unread_more: unread.is_some_and(|(_, more)| more),
        mentioned: badge("mention"),
        muted: badge("notioff"),
        last: text(preview).map(str::to_string),
        at,
    })
}

fn count_of(n: &Node) -> Option<(u32, bool)> {
    count(text(n)?)
}

struct Bubble {
    text: String,
    mine: bool,
    from: Option<String>,
    at: Option<DateTime<Utc>>,
}

/// 말풍선이 차지한 좌우 자리.
type Span = (f64, f64);

fn span<'a>(nodes: impl Iterator<Item = &'a Node>) -> Option<Span> {
    nodes
        .map(|n| (n.x, n.x + n.w))
        .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
}

fn bubble(row: &Node, (left, right): Span, now: DateTime<Local>) -> Option<Bubble> {
    let all: Vec<&Node> = row.walk().skip(1).collect();
    let of = |role: &'static str| all.iter().copied().filter(move |n| n.role == role);
    let texts = || of("AXStaticText");
    let at = texts().find_map(|n| when::exact(n.help.as_deref()?, text(n)?, now));
    // 받은 글 묶음의 첫 줄에만 프로필과 이름이 있다
    let profile = of("AXButton")
        .find(|n| n.desc.is_some() && n.title.is_none() && n.w == n.h && n.x - left < PROFILE_X);
    let from = profile.and_then(|p| {
        texts()
            .filter(|n| n.help.is_none() && (n.y - p.y).abs() <= SAME_LINE)
            .find_map(text)
    });
    let labels = || texts().filter(|n| n.help.is_none() && text(n) != from);
    let photos = || of("AXImage").filter(|n| n.w >= PHOTO_MIN && n.h >= PHOTO_MIN);
    let named = of("AXButton").any(|n| n.title.is_some());
    let (body, (from_x, to_x)) = if let Some(n) = of("AXTextArea").next() {
        (text(n)?.to_string(), span(std::iter::once(n))?)
    } else if named && let Some(l) = labels().next() {
        (
            format!("{FILE} {}", text(l)?),
            span(of("AXButton").filter(|n| n.title.is_some()).chain(labels()))?,
        )
    } else {
        (IMAGE.to_string(), span(photos())?)
    };
    Some(Bubble {
        text: body,
        // 받은 글은 왼쪽(프로필 자리 옆)에, 내 글은 오른쪽 끝에 붙는다
        mine: profile.is_none() && right - to_x < from_x - left,
        from: from.map(str::to_string),
        at,
    })
}

/// 말풍선 표의 줄들 (위에서 아래로). 이어진 글은 이름이 첫 줄에, 시각이 마지막 줄에만 있어 채워 준다.
pub fn messages(rows: &[Node], left: f64, right: f64, now: DateTime<Local>) -> Vec<Message> {
    let mut out: Vec<Bubble> = rows
        .iter()
        .filter_map(|r| bubble(r, (left, right), now))
        .collect();
    let mut from: Option<String> = None;
    for b in &mut out {
        match (&b.from, b.mine) {
            (_, true) => from = None,
            (Some(f), _) => from = Some(f.clone()),
            (None, false) => b.from.clone_from(&from),
        }
    }
    let mut at = None;
    for b in out.iter_mut().rev() {
        b.at = b.at.or(at);
        at = b.at;
    }
    let mut last = None;
    for b in &mut out {
        b.at = b.at.or(last);
        last = b.at;
    }
    out.into_iter()
        .map(|b| Message {
            from: b.from,
            mine: b.mine,
            text: b.text,
            at: b.at,
        })
        .collect()
}

/// 로그인한 화면에만 채팅 탭 단추가 있다.
pub fn logged_in(window: &Node) -> bool {
    window
        .walk()
        .any(|n| n.role == "AXButton" && n.id.as_deref() == Some(CHATS_TAB))
}

/// 목록의 줄인 글(`…`)이 `full` 의 앞부분인가.
pub fn shortened(short: &str, full: &str) -> bool {
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (short, full) = (flat(short), flat(full));
    match short.strip_suffix('…') {
        Some(head) => !head.is_empty() && full.starts_with(head.trim_end()),
        None => short == full,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 21, 13, 5, 0).unwrap()
    }

    fn n(role: &str, (x, y, w, h): (f64, f64, f64, f64)) -> Node {
        Node {
            role: role.into(),
            enabled: true,
            x,
            y,
            w,
            h,
            ..Default::default()
        }
    }

    fn label(value: &str, at: (f64, f64, f64, f64)) -> Node {
        Node {
            value: Some(value.into()),
            ..n("AXStaticText", at)
        }
    }

    fn image(desc: &str) -> Node {
        Node {
            desc: Some(desc.into()),
            ..n("AXImage", (400.0, 20.0, 15.0, 15.0))
        }
    }

    fn row(children: Vec<Node>) -> Node {
        let mut cell = n("AXCell", (0.0, 0.0, 380.0, 60.0));
        cell.children = children;
        let mut row = n("AXRow", (0.0, 0.0, 380.0, 60.0));
        row.children = vec![cell];
        row
    }

    fn preview(text: &str) -> Node {
        let mut s = n("AXScrollArea", (65.0, 38.0, 180.0, 40.0));
        s.children = vec![Node {
            value: Some(text.into()),
            ..n("AXTextArea", (75.0, 38.0, 170.0, 40.0))
        }];
        s
    }

    /// 26.5 영어판의 줄: 인원에 이름표가 있고, 안 읽은 수는 다음 줄에 있다.
    fn list_row(
        badge: Option<&str>,
        name: &str,
        members: Option<&str>,
        time: &str,
        rest: Vec<Node>,
    ) -> Node {
        let mut c = vec![Node {
            desc: Some("Profile".into()),
            ..n("AXButton", (20.0, 15.0, 44.0, 44.0))
        }];
        c.extend(badge.map(image));
        c.push(label(name, (73.0, 17.0, 60.0, 19.0)));
        c.extend(members.map(|m| Node {
            id: Some(MEMBERS.into()),
            ..label(m, (140.0, 17.0, 15.0, 18.0))
        }));
        c.push(label(time, (254.0, 16.0, 51.0, 17.0)));
        c.push(preview("점심 뭐 먹지"));
        c.extend(rest);
        row(c)
    }

    fn unread(s: &str) -> Node {
        label(s, (286.0, 38.0, 13.0, 15.0))
    }

    #[test]
    fn room_rows() {
        let r = |row: Node| room(&row, now()).unwrap();
        let group = r(list_row(
            None,
            "동아리",
            Some("7"),
            "1:03\u{202f}PM",
            vec![unread("5"), image("chatlist icon notioff dark")],
        ));
        assert_eq!(
            (group.kind, group.members, group.unread),
            (RoomKind::Group, Some(7), 5)
        );
        assert!(group.muted && !group.mentioned && group.at.unwrap().minute);
        assert_eq!(group.last.as_deref(), Some("점심 뭐 먹지"));

        // 이름이 숫자인 1:1
        let direct = r(list_row(None, "119", None, "Yesterday", vec![]));
        assert_eq!(
            (
                direct.name.as_str(),
                direct.kind,
                direct.members,
                direct.unread
            ),
            ("119", RoomKind::Direct, None, 0)
        );
        assert!(!direct.at.unwrap().minute);

        let open = r(list_row(
            Some("badge openchat room"),
            "기타 모임",
            Some("1474"),
            "Dec 12",
            vec![image("common icon unread mention"), unread("300+")],
        ));
        assert_eq!(
            (open.kind, open.unread, open.unread_more, open.mentioned),
            (RoomKind::Open, 300, true, true)
        );

        assert_eq!(
            r(list_row(
                Some("badge me en"),
                "알렉스",
                None,
                "9:10 AM",
                vec![]
            ))
            .kind,
            RoomKind::Me
        );
    }

    /// 26.10 한국어판: 이름 앞에 종류가 붙고, 인원에 이름표가 없다.
    #[test]
    fn room_rows_of_a_later_version() {
        let later = row(vec![
            label("오픈채팅, Room-Open", (80.0, 160.0, 160.0, 18.0)),
            label("12", (245.0, 161.0, 20.0, 16.0)),
            label("어제", (320.0, 160.0, 40.0, 16.0)),
            label("5", (330.0, 182.0, 24.0, 18.0)),
            Node {
                value: Some("안녕하세요".into()),
                ..n("AXTextArea", (80.0, 180.0, 170.0, 40.0))
            },
        ]);
        let r = room(&later, now()).unwrap();
        assert_eq!(
            (r.name.as_str(), r.kind, r.members, r.unread),
            ("Room-Open", RoomKind::Open, Some(12), 5)
        );
    }

    #[test]
    fn friends_are_not_rooms() {
        assert_eq!(
            room(&row(vec![label("민지", (73.0, 17.0, 60.0, 19.0))]), now()),
            None
        );
    }

    fn time(t: &str, x: f64) -> Node {
        Node {
            help: Some("12/21/26".into()),
            ..label(t, (x, 80.0, 47.0, 16.0))
        }
    }

    fn body(text: &str, x: f64, w: f64) -> Node {
        Node {
            value: Some(text.into()),
            ..n("AXTextArea", (x, 40.0, w, 16.0))
        }
    }

    fn sender(name: &str) -> [Node; 2] {
        [
            Node {
                desc: Some("Profile".into()),
                ..n("AXButton", (10.0, 10.0, 36.0, 36.0))
            },
            label(name, (55.0, 9.0, 36.0, 18.0)),
        ]
    }

    fn read(rows: Vec<Node>) -> Vec<Message> {
        messages(&rows, 0.0, 380.0, now())
    }

    #[test]
    fn bubbles_carry_the_sender_and_the_minute() {
        let [p, s] = sender("하준");
        let day = row(vec![n("AXButton", (96.0, 9.0, 188.0, 28.0))]);
        let got = read(vec![
            day,
            row(vec![p, s, body("회의 언제야?", 60.0, 120.0)]),
            row(vec![
                body("내일이던가", 60.0, 100.0),
                time("1:03 PM", 170.0),
            ]),
            row(vec![body("내일 3시", 292.0, 70.0), time("1:04 PM", 240.0)]),
            row(vec![]),
        ]);
        let line = |m: &Message| (m.from.clone(), m.mine, m.text.clone());
        assert_eq!(
            got.iter().map(line).collect::<Vec<_>>(),
            vec![
                (Some("하준".into()), false, "회의 언제야?".into()),
                (Some("하준".into()), false, "내일이던가".into()),
                (None, true, "내일 3시".into()),
            ]
        );
        assert_eq!(got[0].at, got[1].at);
        assert_eq!((got[2].at.unwrap() - got[1].at.unwrap()).num_minutes(), 1);
    }

    /// 여러 장을 묶은 내 사진은 첫 장이 가운데보다 왼쪽에 있다.
    #[test]
    fn photos_and_files() {
        let share = Node {
            desc: Some("Share".into()),
            ..n("AXButton", (66.0, 60.0, 31.0, 31.0))
        };
        let photo = |x| n("AXImage", (x, 10.0, 85.0, 85.0));
        let button = |t: &str| Node {
            title: Some(t.into()),
            ..n("AXButton", (146.0, 100.0, 51.0, 18.0))
        };
        let [p, s] = sender("민지");
        let got = read(vec![
            row(vec![
                share,
                photo(115.0),
                photo(200.0),
                photo(284.0),
                time("9:00 AM", 63.0),
            ]),
            row(vec![
                p,
                s,
                label("견적서.pdf", (66.0, 50.0, 120.0, 17.0)),
                label("Size: 3.9MB", (66.0, 70.0, 65.0, 17.0)),
                button("Open"),
            ]),
        ]);
        assert_eq!((got[0].mine, got[0].text.as_str()), (true, "[image]"));
        assert_eq!(
            (got[1].mine, got[1].text.as_str()),
            (false, "[file] 견적서.pdf")
        );
        assert_eq!(got[1].from.as_deref(), Some("민지"));
    }

    #[test]
    fn shortened_previews() {
        assert!(shortened(
            "청산도 소통방입니다\n정보만…",
            "청산도 소통방입니다\n정보만 필요하신 분은"
        ));
        assert!(shortened("ㅇㅋ", "ㅇㅋ"));
        assert!(!shortened("ㅇㅋ", "ㅇㅋㅇㅋ"));
        assert!(!shortened("…", "아무 글"));
    }
}
