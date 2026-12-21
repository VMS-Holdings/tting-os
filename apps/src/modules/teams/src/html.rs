//! Teams 메시지의 HTML 을 글로. 멘션은 `@이름`, 답글이 인용한 글은 `> `, 그림은 `[image]` 로 남긴다.

/// 줄을 바꾸는 태그.
const BREAKS: [&str; 13] = [
    "br",
    "p",
    "div",
    "li",
    "ul",
    "ol",
    "tr",
    "table",
    "pre",
    "blockquote",
    "h1",
    "h2",
    "h3",
];
const HIDDEN: [&str; 3] = ["script", "style", "title"];

#[derive(Default)]
struct Out {
    text: String,
    /// 인용 안의 깊이
    quotes: usize,
}

impl Out {
    fn push(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        if self.quotes > 0 && (self.text.is_empty() || self.text.ends_with('\n')) {
            self.text.push_str("> ");
        }
        self.text.push_str(s);
    }

    fn line(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text.push('\n');
        }
    }
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let before = rest[..i].chars().next_back();
        let after = rest[i + name.len()..].trim_start();
        rest = &rest[i + name.len()..];
        let Some(v) = after
            .strip_prefix('=')
            .filter(|_| before.is_some_and(char::is_whitespace))
        else {
            continue;
        };
        let v = v.trim_start();
        let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''));
        return match quote {
            Some(q) => v[1..].split(q).next(),
            None => v.split_whitespace().next(),
        };
    }
    None
}

fn is_mention(tag: &str) -> bool {
    attr(tag, "itemtype").is_some_and(|t| t.ends_with("/Mention"))
}

/// 태그가 끝나는 `>`. 따옴표 안의 것은 아니다.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (None, '>') => return Some(i),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            _ => {}
        }
    }
    None
}

pub fn text(html: &str) -> String {
    let mut out = Out::default();
    let mut rest = html;
    // 여는 `<a>` 의 주소와 그 글이 시작한 자리
    let mut link: Option<(String, usize)> = None;
    let mut hidden: Option<String> = None;
    while let Some(i) = rest.find('<') {
        let (before, tag) = rest.split_at(i);
        if hidden.is_none() {
            out.push(&words(before));
        }
        // 닫히지 않은 `<` 는 태그가 아니라 글이다
        let Some(end) = tag_end(tag) else {
            rest = "";
            out.push(&words(tag));
            break;
        };
        let inside = &tag[1..end];
        rest = &tag[end + 1..];
        let closing = inside.starts_with('/');
        let name: String = inside
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase();
        if let Some(h) = &hidden {
            if closing && *h == name {
                hidden = None;
            }
            continue;
        }
        if HIDDEN.contains(&name.as_str()) && !closing {
            hidden = Some(name);
            continue;
        }
        match name.as_str() {
            "img" | "emoji" if !closing => {
                let emoji = name == "emoji"
                    || attr(inside, "itemtype").is_some_and(|t| t.ends_with("/Emoji"));
                match attr(inside, "alt").filter(|a| emoji && !a.is_empty()) {
                    Some(a) => out.push(&entities(a)),
                    None if emoji => {}
                    None => out.push("[image]"),
                }
            }
            "at" if !closing => out.push("@"),
            _ if !closing && is_mention(inside) => out.push("@"),
            "a" if !closing => {
                let href = attr(inside, "href").map(entities);
                link = href
                    .filter(|h| h.starts_with("http"))
                    .map(|h| (h, out.text.len()));
            }
            "a" => {
                if let Some((href, at)) = link.take() {
                    let shown = out.text[at..].trim().trim_end_matches('…').to_string();
                    if shown.is_empty() {
                        out.push(&href);
                    } else if !href.contains(shown.as_str()) {
                        out.push(&format!(" ({href})"));
                    }
                }
            }
            "blockquote" => {
                out.line();
                out.quotes = match closing {
                    true => out.quotes.saturating_sub(1),
                    false => out.quotes + 1,
                };
            }
            // 줄바꿈은 여는 쪽에서 한 번. 빈 줄은 `<p>&nbsp;</p>` 로 온다
            "br" => out.text.push('\n'),
            "li" if !closing => {
                out.line();
                out.push("- ");
            }
            n if BREAKS.contains(&n) => out.line(),
            "td" | "th" if closing => out.push(" "),
            _ => {}
        }
    }
    if hidden.is_none() {
        out.push(&words(rest));
    }
    tidy(&out.text)
}

/// HTML 의 줄바꿈은 빈칸이다. `<br>` 뒤에 붙은 줄바꿈은 뜻이 없다.
fn words(s: &str) -> String {
    let s = entities(s.trim_start_matches(['\r', '\n']));
    s.replace("\r\n", "\n").replace('\u{a0}', " ")
}

fn tidy(s: &str) -> String {
    let mut out = String::new();
    let mut blank = 0;
    for l in s.lines().map(str::trim_end) {
        blank = if l.is_empty() { blank + 1 } else { 0 };
        if blank <= 1 {
            out.push_str(l);
            out.push('\n');
        }
    }
    out.trim().to_string()
}

pub fn entities(s: &str) -> String {
    /// `&` 부터 `;` 까지의 글자 수
    const LONGEST: usize = 10;
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(LONGEST).find(|(_, c)| *c == ';');
        let c = end.and_then(|(e, _)| Some((entity(&rest[1..e])?, e + 1)));
        let (c, n) = c.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[n..];
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    if let Some(n) = name.strip_prefix('#') {
        let code = match n.strip_prefix(['x', 'X']) {
            Some(h) => u32::from_str_radix(h, 16).ok()?,
            None => n.parse().ok()?,
        };
        return char::from_u32(code);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "middot" => '·',
        "bull" => '•',
        _ => return None,
    })
}

/// 글을 HTML 에 그대로 보이게.
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_teams_writes() {
        for (html, want) in [
            ("<p>시험 2 &lt;b&gt; a &amp; b</p>", "시험 2 <b> a & b"),
            ("<p>시험 4<br />\r\n둘째 줄</p>", "시험 4\n둘째 줄"),
            (
                "<p>- 하나</p>\n<p>&nbsp;</p>\n<p>- 둘</p>",
                "- 하나\n\n- 둘",
            ),
            (
                "<ul><li>하나</li><li>둘</li></ul><p>끝</p>",
                "- 하나\n- 둘\n끝",
            ),
            (
                r#"<p><span itemtype="http://schema.skype.com/Mention" itemscope itemid="0">Mina Park</span>&nbsp;확인 부탁해요 <emoji id="yes" alt="👍" title="Yes"></emoji></p>"#,
                "@Mina Park 확인 부탁해요 👍",
            ),
            (r#"<p>전체 <at id="0">Sam</at></p>"#, "전체 @Sam"),
            (
                r#"<blockquote itemscope itemtype="http://schema.skype.com/Reply" itemid="17"><strong itemprop="mri" itemid="8:orgid:x">Leo Kim</strong><span itemprop="time" itemid="17"></span><p itemprop="preview">내일 3시?</p></blockquote><p>좋아요</p>"#,
                "> Leo Kim\n> 내일 3시?\n좋아요",
            ),
            (
                r#"<p><img alt="image" src="https://x" itemtype="http://schema.skype.com/AMSImage"></p>"#,
                "[image]",
            ),
            (
                r#"<a href="https://example.com/a?b=1&amp;c=2" title="x > y">보고서</a> · <a href="https://example.com/">https://example.com/</a>"#,
                "보고서 (https://example.com/a?b=1&c=2) · https://example.com/",
            ),
            (
                "AT&T 1 < 2 &unknown; &#44032;&#x21;",
                "AT&T 1 < 2 &unknown; 가!",
            ),
            ("<style>p{}</style><p>본문</p>", "본문"),
            ("", ""),
        ] {
            assert_eq!(text(html), want, "{html}");
        }
        assert_eq!(
            entities("AT&T &unknown; &#44032;&#x21; &"),
            "AT&T &unknown; 가! &"
        );
        assert_eq!(text(&escape("a < b & c > d")), "a < b & c > d");
    }
}
