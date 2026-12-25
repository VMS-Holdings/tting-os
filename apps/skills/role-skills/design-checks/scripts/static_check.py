#!/usr/bin/env python3
"""화면 소스를 글로만 읽어, 그려 보지 않아도 확실한 결함을 센다.

    python3 static_check.py settings.html
    python3 static_check.py settings.html settings.css --accent=--color-accent
    python3 static_check.py src/Settings.tsx --json

화면 하나와 그 화면이 쓰는 CSS 를 함께 넘긴다. HTML 이 상대 경로로 잇는 스타일시트는 따라가 읽는다.
「고칠 것」이 하나라도 있으면 1 로 끝난다. 「볼 것」은 맞는 경우도 있어 읽고 판단한다.
소스 글만 읽으므로 스크립트가 그려 넣는 내용, 실제 크기와 정렬, 전환의 중간은 보지 못한다.
눈에 보이는 글과 강조색 면은 HTML 파일에서만 센다.
"""
import argparse
import json
import re
import sys
from html.parser import HTMLParser
from pathlib import Path

FIX, LOOK = "고칠 것", "볼 것"
LIMITS = {"간격": 10, "글자 크기": 7, "글자 굵기": 3, "모서리": 4, "그림자": 3, "색": 12}
ACCENT_LIMIT = 3
VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"}
NOT_COPY = {"script", "style", "code", "pre", "kbd", "samp", "template", "textarea", "title"}
RAW = [
    (FIX, "raw-enum", r"\b[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+\b", "enum 값이 그대로 보인다. 사람이 읽는 말로 바꾼다"),
    (FIX, "raw-datetime", r"\b\d{4}-\d{2}-\d{2}T\d{2}:\d{2}", "ISO 날짜가 그대로 보인다. 이웃 화면의 날짜 모양으로 바꾼다"),
    (FIX, "raw-null", r"(?<![\w.])(?:null|undefined|NaN)(?![\w.])|\[object Object\]", "빈 값이 그대로 보인다. 값이 없을 때의 문구를 정한다"),
    (FIX, "raw-id", r"\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b", "id 가 그대로 보인다. 대상의 이름으로 부른다"),
    (LOOK, "raw-word", r"\b(?:PENDING|WAITING|QUEUED|SCHEDULED|READY|ACTIVE|INACTIVE|ENABLED|DISABLED|RUNNING|PROCESSING|PAUSED|STOPPED"
                       r"|SUSPENDED|BLOCKED|FAILED|SUCCESS|ERROR|CANCELL?ED|COMPLETED?|DONE|CLOSED|EXPIRED|APPROVED|REJECTED"
                       r"|DELETED|ARCHIVED|PUBLISHED|DRAFT|UNKNOWN|TRUE|FALSE|NONE)\b"
                       r"|\b[a-z][a-z0-9]*(?:_[a-z0-9]+)+\b", "상태 값이나 식별자로 보이는 말이 있다. 사용자가 쓰는 말인지 본다"),
    (LOOK, "dot-separator", r"\S ?[·•∙ㆍ] ?\S", "정보를 가운뎃점으로 이어 늘어놓았다. 이웃 화면이 그렇게 쓰지 않으면 따로 둔다"),
    (LOOK, "emoji", "[\U0001F300-\U0001FAFF\u2600-\u27BF\u2B50]", "이모지나 기호 글자를 아이콘 자리에 썼다"),
]


class Page(HTMLParser):
    """요소와 눈에 보이는 글을 모은다."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.elements, self.texts, self.open, self.mute = [], [], [], 0

    def handle_starttag(self, tag, attrs):
        element = {"tag": tag, "attrs": {key: value or "" for key, value in attrs}, "text": ""}
        self.elements.append(element)
        self.texts += [element["attrs"][key] for key in ("placeholder", "aria-label", "alt") if element["attrs"].get(key)]
        if tag not in VOID:
            self.open.append(element)
            self.mute += tag in NOT_COPY

    def handle_endtag(self, tag):
        for index in range(len(self.open) - 1, -1, -1):
            if self.open[index]["tag"] == tag:
                self.mute -= sum(closed["tag"] in NOT_COPY for closed in self.open[index:])
                del self.open[index:]
                break

    def handle_data(self, data):
        text = " ".join(data.split())
        if text and self.open:
            self.open[-1]["text"] += text + " "
        if text and not self.mute:
            self.texts.append(text)


def css_rules(css):
    """(선택자, 선언) 쌍을 낸다. @media 같은 묶음은 안으로 들어가고 @keyframes 는 건너뛴다."""
    rules, start = [], 0
    while True:
        brace = css.find("{", start)
        if brace < 0:
            return rules
        prelude = re.split(r"[;}]", css[start:brace])[-1].strip()
        depth, end = 1, brace + 1
        while end < len(css) and depth:
            depth += {"{": 1, "}": -1}.get(css[end], 0)
            end += 1
        body = css[brace + 1:end - 1]
        if re.match(r"@(?:media|supports|layer|container)\b", prelude):
            rules += css_rules(body)
        elif not prelude.startswith("@"):
            rules.append((prelude, body))
        start = end


class Bundle:
    """넘긴 파일들을 화면 하나로 묶는다."""

    def __init__(self, paths):
        self.css, self.script, self.markup, self.handlers, self.pages, self.notes, self.seen = "", "", "", "", [], [], set()
        for path in paths:
            self.add(path)
        self.css = re.sub(r"/\*.*?\*/", " ", self.css, flags=re.S)
        inline = " ; ".join(re.findall(r"""style\s*=\s*["']([^"']*)""", self.markup))
        self.styles = self.css + "\n" + inline
        self.rules = css_rules(self.css)

    def add(self, path):
        if path.resolve() in self.seen:
            return
        self.seen.add(path.resolve())
        text = path.read_text(encoding="utf-8", errors="ignore")
        suffix = path.suffix.lower()
        if suffix == ".css":
            self.css += "\n" + text
        elif suffix in (".html", ".htm"):
            self.css += "\n" + "\n".join(re.findall(r"<style\b[^>]*>(.*?)</style>", text, re.S | re.I))
            self.script += "\n" + "\n".join(re.findall(r"<script\b[^>]*>(.*?)</script>", text, re.S | re.I))
            markup = re.sub(r"<(style|script)\b[^>]*>.*?</\1>|<!--.*?-->", " ", text, flags=re.S | re.I)
            self.markup += "\n" + markup
            self.handlers += " ".join(re.findall(r"""\son\w+\s*=\s*["']([^"']*)""", markup))
            page = Page()
            page.feed(markup)
            self.pages.append((path.name, page))
            for link in re.findall(r"<link\b[^>]*>", markup, re.I):
                href = re.search(r"""href\s*=\s*["']([^"'?#]+)""", link)
                if not re.search(r"stylesheet", link, re.I) or not href:
                    continue
                sheet = path.parent / href.group(1)
                if "//" not in href.group(1) and sheet.is_file():
                    self.add(sheet)
                else:
                    self.notes.append(f"읽지 못한 스타일시트: {href.group(1)}. 그 CSS 가 정한 모양은 이 결과에 들어 있지 않다.")
        else:
            self.css += "\n" + text
            self.script += "\n" + text
            self.markup += "\n" + text
            self.handlers += text
            for name in re.findall(r"""import\s[^;'"]*["']([^"']+\.css)["']""", text):
                sheet = path.parent / name
                if name.startswith(".") and sheet.is_file():
                    self.add(sheet)
                else:
                    self.notes.append(f"읽지 못한 스타일시트: {name}. 그 CSS 가 정한 모양은 이 결과에 들어 있지 않다.")


def aims_at(selector, tag, raw, kind=""):
    """선택자가 이 태그나 이 요소의 class, id 를 가리키는지 본다."""
    typed = re.findall(r"""\[type\s*[~|^$*]?=\s*["']?([\w-]+)""", selector)
    if tag == "input" and typed:
        return kind in typed
    classes = " ".join(re.findall(r"""class(?:Name)?\s*=\s*["']([^"']*)""", raw)).split()
    ident = re.search(r"""\bid\s*=\s*["']([^"']+)""", raw)
    names = [rf"(?<![\w.#-]){tag}(?![\w-])"] + [rf"\.{re.escape(name)}(?![\w-])" for name in classes]
    if ident:
        names.append(rf"#{re.escape(ident.group(1))}(?![\w-])")
    return any(re.search(name, selector) for name in names)


def unstyled(bundle, raws, tag, wanted):
    """wanted 선언을 받지 못한 태그만 남긴다."""
    selectors = [selector for selector, body in bundle.rules if re.search(wanted, body)]
    left = []
    for raw in raws:
        typed = re.search(r"""type\s*=\s*\{?\s*["']?([\w-]+)""", raw)
        kind = typed.group(1).lower() if typed else ""
        inline = re.search(r"""style\s*=\s*["']([^"']*)""", raw)
        handled = (inline and re.search(wanted, inline.group(1))) or re.search(r"appearance-none|sr-only|visually-hidden|accent-", raw)
        if not handled and not any(aims_at(selector, tag, raw, kind) for selector in selectors):
            left.append(raw)
    return left


def defaults(bundle):
    """브라우저가 대신 채운 모양."""
    markup = bundle.markup
    pickers = re.findall(r"""<input\b[^>]*\btype\s*=\s*\{?\s*["']?(date|time|datetime-local|month|week)\b""", markup, re.I)
    if pickers:
        yield FIX, "native-date", (f"브라우저 기본 날짜·시간 입력이 {len(pickers)}개다({', '.join(sorted(set(pickers)))}). "
                                   "기간 프리셋이나 제품의 날짜 고르기 컴포넌트로 바꾼다.")
    left = unstyled(bundle, re.findall(r"<select\b[^>]*>", markup, re.I), "select", r"appearance\s*:\s*none")
    if left:
        yield FIX, "native-select", f"선택 상자 {len(left)}개가 브라우저 기본 화살표와 상자로 그려진다. appearance 를 지우고 높이, 테두리, 화살표를 정한다."
    toggles = re.findall(r"""<input\b[^>]*\btype\s*=\s*\{?\s*["']?(?:checkbox|radio)\b[^>]*>""", markup, re.I)
    drawn = r"appearance\s*:\s*none|accent-color|opacity\s*:\s*0(?![.\d])|display\s*:\s*none|clip(?:-path)?\s*:"
    left = unstyled(bundle, toggles, "input", drawn)
    if left:
        yield FIX, "native-toggle", f"체크박스나 라디오 {len(left)}개가 브라우저 기본 모양과 기본 색으로 그려진다. 모양을 정하거나 제품의 컴포넌트로 바꾼다."
    if bundle.pages:
        bare = [raw for raw in re.findall(r"<button\b[^>]*>", markup, re.I) if not re.search(r"\b(?:class|style|id)\s*=", raw)]
        if bare and not any(re.search(r"(?<![\w.#-])button(?![\w-])", selector) for selector, _ in bundle.rules):
            yield FIX, "native-button", f"버튼 {len(bare)}개에 class 도 button 규칙도 없어 브라우저 기본 모양으로 그려진다."
    called = bundle.script + " " + bundle.handlers
    if re.search(r"(?<![\w.$])(?<!function )(?:window\.)?(?:alert|confirm|prompt)\(", called):
        yield FIX, "native-dialog", "브라우저 기본 alert, confirm, prompt 를 부른다. 제품의 대화상자나 되돌리기로 바꾼다."
    tips = re.findall(r"<(?!iframe\b|abbr\b|link\b)[a-zA-Z][\w-]*\b[^<>]*\stitle\s*=", markup)
    if tips:
        yield LOOK, "title-tooltip", f"title 속성으로 띄우는 기본 툴팁이 {len(tips)}곳이다. 제품의 툴팁 컴포넌트가 있으면 그것을 쓴다."


def states(bundle):
    """누를 수 있는 요소의 상태와 움직임."""
    def has(css, utility):
        return re.search(css, bundle.styles) or re.search(utility, bundle.markup)

    clickable = re.search(r"""<(?:button|select|summary)\b|<a\s[^<>]*\bhref|role\s*=\s*["'](?:button|tab|menuitem|switch|checkbox|radio|link)"""
                          r"""|<[a-z][\w-]*\b[^<>]*\bon[cC]lick\s*=""", bundle.markup)
    focus = has(r":focus(?:-visible)?(?![\w-])", r"\bfocus(?:-visible)?:")
    if clickable and not has(r":hover", r"\bhover:"):
        yield FIX, "no-hover", "누를 수 있는 요소가 있는데 마우스를 올렸을 때(:hover)의 모양이 없다."
    if clickable and not has(r":active|\[data-pressed", r"\bactive:"):
        yield FIX, "no-active", "누를 수 있는 요소가 있는데 누르는 순간(:active)의 모양이 없다."
    if has(r"outline\s*:\s*(?:none|0)\b", r"\boutline-none\b") and not focus:
        yield FIX, "outline-removed", "outline 을 지웠는데 대신할 키보드 포커스 표시(:focus-visible)가 없다."
    elif clickable and not focus:
        yield FIX, "no-focus", "누를 수 있는 요소가 있는데 키보드 포커스(:focus-visible)의 모양이 없다."
    used = re.search(r"<[^<>]*\s(?:aria-)?disabled\b|\.disabled\s*=", bundle.markup + bundle.script)
    if used and not has(r":disabled|\[disabled|\[aria-disabled|\.(?:is-)?disabled\b", r"\bdisabled:"):
        yield FIX, "no-disabled", "disabled 를 쓰는데 그 상태의 모양이 없다."
    if re.search(r"transition(?:-property)?\s*:\s*all\b", bundle.styles):
        yield FIX, "transition-all", "transition 을 모든 속성에 걸었다. 바뀌는 속성만 적는다."
    if re.search(r"@keyframes|(?<![\w-])(?:transition|animation)\s*:", bundle.styles) and not has(r"prefers-reduced-motion", r"\bmotion-(?:reduce|safe):"):
        yield FIX, "no-reduced-motion", "움직임이 있는데 prefers-reduced-motion 에서 끄는 규칙이 없다."


def lengths(styles, props):
    found = set()
    for declaration in re.finditer(rf"(?<![\w-])(?:{props})\s*:\s*([^;{{}}]+)", styles):
        found.update(re.findall(r"-?\d*\.?\d+(?:px|rem|em)\b", declaration.group(1)))
    return sorted(found, key=lambda value: float(re.match(r"-?\d*\.?\d+", value).group()))


def scatter(bundle):
    """직접 적은 값이 몇 가지로 흩어졌는지."""
    styles = bundle.styles
    kinds = {
        "간격": lengths(styles, r"padding(?:-[\w-]+)?|gap|row-gap|column-gap"),
        "글자 크기": lengths(styles, "font-size"),
        "글자 굵기": sorted(set(re.findall(r"font-weight\s*:\s*(\w+)", styles))),
        "모서리": [value for value in lengths(styles, r"border(?:-[\w-]+)?-radius") if not value.startswith("999")],
        "그림자": sorted({shadow.strip() for shadow in re.findall(r"box-shadow\s*:\s*([^;}]+)", styles)} - {"none"}),
    }
    for name, values in kinds.items():
        if len(values) > LIMITS[name]:
            listed = "" if name == "그림자" else f": {', '.join(values)}"
            yield LOOK, "scatter", f"{name} 값이 {len(values)}가지다({LIMITS[name]}가지까지){listed}. 단계를 변수로 정하고 그 변수만 쓴다."
    colors = {color.lower() for color in re.findall(r"#[0-9a-fA-F]{3,8}\b", styles)}
    if len(colors) > LIMITS["색"] and len(re.findall(r"--[\w-]+\s*:", styles)) < LIMITS["색"] // 2:
        yield LOOK, "scatter", f"변수 없이 직접 적은 색이 {len(colors)}가지다({LIMITS['색']}가지까지). 색을 변수로 한 곳에서 정한다."
    gaps = len(re.findall(r"(?<![\w-])(?:gap|row-gap|column-gap)\s*:", styles))
    margins = len(re.findall(r"(?<![\w-])margin(?:-[\w-]+)?\s*:\s*(?!0\s*[;}]|0 auto|auto)", styles))
    if margins > gaps and margins > 6:
        yield LOOK, "margin-over-gap", f"margin 선언이 {margins}번, gap 선언이 {gaps}번이다. 요소 사이는 부모의 gap 으로 띄운다."
    if re.search(r"-gradient\(", styles) and not re.search(r"-gradient\([^;{}]*url\(|url\([^;{}]*-gradient\(", styles):
        yield LOOK, "gradient", "그라디언트를 썼다. 사진 위에 얹는 UI 가 아니면 뺀다."
    if re.search(r"<t[dh]\b", bundle.markup) and not re.search(r"tabular-nums", styles + bundle.markup):
        yield LOOK, "no-tabular-nums", "표에 숫자가 나란히 놓이는데 tabular-nums 가 없어 자릿수가 어긋날 수 있다."
    if re.search(r"""content\s*:\s*["']\s*[·•∙ㆍ]|join\(\s*['"`]\s*[·•∙ㆍ]""", styles + bundle.script):
        yield LOOK, "dot-separator", "CSS content 나 join 으로 가운뎃점을 넣어 정보를 잇는다."


def raw_values(bundle):
    """눈에 보이는 글에 날것으로 남은 값."""
    for name, page in bundle.pages:
        for level, rule, pattern, message in RAW:
            hits = [text for text in page.texts if re.search(pattern, text, re.ASCII)]
            if hits:
                shown = ", ".join(f"「{text[:40]}」" for text in hits[:4])
                yield level, rule, f"{name}: {message}. {len(hits)}곳: {shown}"


def last_compound(selector):
    """맨 오른쪽 덩어리를 (태그, class 들, id, 속성들) 로 푼다. 셀 수 없으면 None 이다."""
    selector = re.sub(r"::?(?:before|after)\b", "", selector.strip())
    parts = re.split(r"(?:\s*[>+~]\s*|\s+)(?![^\[(]*[\])])", selector)
    last = parts[-1]
    bare = re.sub(r"\[[^\]]*\]", "", last)
    sibling = re.search(r"[+~]\s*$", selector[:len(selector) - len(last)])
    if sibling or re.search(r":(?!checked\b|disabled\b)[\w-]", bare) or re.search(r"[~|^$*]=", last):
        return None
    tag = re.match(r"[a-zA-Z][\w-]*", last)
    attrs = re.findall(r"""\[([\w-]+)(?:=\s*["']?([^"'\]]*)["']?)?\]""", last)
    attrs += [(name, "") for name in re.findall(r":(checked|disabled)\b", bare)]
    return (tag.group().lower() if tag else "", re.findall(r"\.([\w-]+)", bare), re.findall(r"#([\w-]+)", bare), attrs)


def fits(element, compound):
    tag, classes, idents, attrs = compound
    have = element["attrs"]
    return ((not tag or tag == element["tag"]) and set(classes) <= set(have.get("class", "").split())
            and all(have.get("id") == ident for ident in idents)
            and all(name in have and (not value or have[name] == value) for name, value in attrs))


def accent(bundle, given):
    """강조색으로 채운 면을 HTML 파일마다 센다."""
    if not bundle.pages:
        return
    names = list(given)
    if not names:
        declared = re.findall(r"(--[\w-]*(?:accent|primary|brand)[\w-]*)\s*:\s*([^;}]+)", bundle.css, re.I)
        skip = {"hover", "active", "pressed", "focus", "text", "fg", "foreground", "on", "soft", "weak", "subtle", "light", "muted", "tint",
                "border", "ring", "shadow"}
        names = [name for name, value in declared
                 if not skip & set(name.lower().split("-")) and re.match(r"\s*(?:#|rgb|hsl|ok|lab|lch|color\(|var\(|[a-z]+\s*$)", value)]
        names += [value.strip() for name, value in declared if name in names and re.match(r"\s*#[0-9a-fA-F]{3,8}\s*$", value)]
    if not names:
        bundle.notes.append("강조색을 찾지 못해 채운 면을 세지 않았다. --accent=<색 값이나 변수 이름> 으로 알려 준다.")
        return
    names = list(dict.fromkeys(names))
    wanted = "|".join(rf"var\(\s*{re.escape(name)}\s*[,)]" if name.startswith("--") else re.escape(name) for name in names)
    fill = re.compile(rf"(?<![\w-])background(?:-color)?\s*:[^;{{}}]*(?:{wanted})", re.I)
    compounds, unknown = [], []
    for selector_list, body in bundle.rules:
        if not fill.search(body):
            continue
        for selector in selector_list.split(","):
            if re.search(r":(?:hover|active|focus)", selector):
                continue
            compound = last_compound(selector)
            if compound is None or not any(compound):
                unknown.append(selector.strip())
            else:
                compounds.append(compound)
    for name, page in bundle.pages:
        filled = []
        for element in page.elements:
            classes = element["attrs"].get("class", "").split()
            inline = fill.search(element["attrs"].get("style", ""))
            if inline or any(item in classes for item in names) or any(fits(element, compound) for compound in compounds):
                label = element["tag"] + "".join("." + item for item in classes[:2])
                filled.append(f"{label} 「{element['text'].strip()[:16]}」" if element["text"].strip() else label)
        bundle.notes.append(f"{name}: 강조색({', '.join(names)})으로 채운 면 {len(filled)}개")
        if len(filled) > ACCENT_LIMIT:
            yield LOOK, "accent-fill", (f"{name}: 강조색으로 채운 면이 {len(filled)}개다(한 화면에 {ACCENT_LIMIT}개까지). "
                                        f"파일에 화면이 여럿이면 화면마다 나눠 센다: {', '.join(filled[:8])}")
    if unknown:
        bundle.notes.append(f"세지 못한 강조색 선택자(직접 센다): {', '.join(sorted(set(unknown)))}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("paths", nargs="+", type=Path, metavar="FILE")
    parser.add_argument("--accent", action="append", default=[], metavar="색",
                        help="강조색. 색 값, 변수 이름(--accent=--color-accent), 유틸리티 class 이름 가운데 하나. 여러 번 쓸 수 있다")
    parser.add_argument("--json", action="store_true", help="결과를 JSON 으로 낸다")
    args = parser.parse_args()
    missing = [str(path) for path in args.paths if not path.is_file()]
    if missing:
        parser.error(f"파일이 없다: {', '.join(missing)}")

    bundle = Bundle(args.paths)
    findings = [finding for check in (defaults, states, raw_values) for finding in check(bundle)]
    findings += list(accent(bundle, args.accent)) + list(scatter(bundle))
    fixes = sum(level == FIX for level, _, _ in findings)
    if args.json:
        rows = [{"level": level, "rule": rule, "message": message} for level, rule, message in findings]
        print(json.dumps({"files": [str(path) for path in args.paths], "findings": rows, "notes": bundle.notes}, ensure_ascii=False, indent=2))
    else:
        print(", ".join(str(path) for path in args.paths))
        for level, rule, message in findings:
            print(f"  {level:<5} {rule:<17} {message}")
        for note in bundle.notes:
            print(f"  알림  {note}")
        print(f"  고칠 것 {fixes}건, 볼 것 {len(findings) - fixes}건")
    return 1 if fixes else 0


if __name__ == "__main__":
    sys.exit(main())
