#!/usr/bin/env python3
"""PR 본문(markdown)에서 GitHub 이 뜻과 다르게 그릴 곳을 줄 번호와 함께 찾는다.

    python3 pr_body_lint.py 본문.md
    cat 본문.md | python3 pr_body_lint.py -

찾는 것
  물결표   6~15분 처럼 쓴 범위. 같은 문단에 둘이 있으면 그 사이가 취소선이 된다
  밑줄     __init__, _name, total_ 처럼 낱말 끝에 닿은 밑줄. 짝이 생기면 기울임이나 굵게가 된다
  별표     src/*/test/*, *.log, 2*3*4 처럼 글자에 붙은 별표. 짝이 생기면 기울임이 된다
  꺾쇠     <owner>, List<String> 처럼 태그로 읽혀 사라지는 글
  표       값 안의 | 때문에 칸이 밀려 버려지는 줄. 백틱 안의 | 도 칸을 가른다
  summary  </summary> 바로 아래에 빈 줄이 없어 목록이 글자 그대로 나오는 곳

코드 블록, 백틱 안, 주소는 보지 않는다(표의 | 만 백틱 안도 본다). 찾은 곳이 있으면 1 로 끝난다.
흔한 꼴만 잡는다. 올린 뒤 그려진 모습을 한 번 본다.
"""
import re
import string
import sys
import unicodedata
from pathlib import Path

# GitHub 이 남겨 두는 태그. 여기 없는 태그는 지워진다.
ALLOWED = set("""a abbr b bdo blockquote br caption cite code dd del details dfn div dl dt em figcaption figure
h1 h2 h3 h4 h5 h6 hr i img ins kbd li mark ol p picture pre q rp rt ruby s samp small source span strike strong
sub summary sup table tbody td tfoot th thead time tr tt ul var video wbr""".split())
FENCE = re.compile(r"^\s{0,3}(`{3,}|~{3,})")
CODE = re.compile(r"(`+)(?!`).*?(?<!`)\1(?!`)")
LINK = re.compile(r"https?://[^\s)>\]]+|(?<=\])\([^)\s]*\)")
QUOTE = re.compile(r"^\s{0,3}>\s?")
BLOCK_START = re.compile(r"^\s*(?:[-*+]\s|\d+[.)]\s|#{1,6}\s)")
DELIMITER = re.compile(r"^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$")
PIPE = re.compile(r"(?<!\\)\|")
TILDE = re.compile(r"(?<![\\~])~(?!~)")
TAG = re.compile(r"<(/?)([A-Za-z][A-Za-z0-9-]*)([^<>]*)>")


def blank(match):
    return re.sub(r"[^\n]", " ", match.group(0))


def space(char):
    return char is None or char.isspace()


def punct(char):
    return char is not None and (char in string.punctuation or unicodedata.category(char)[0] in "PS")


def around(text, match):
    before = text[match.start() - 1] if match.start() else None
    after = text[match.end()] if match.end() < len(text) else None
    return before, after


def cells(line):
    text = line.strip()
    text = text[1:] if text.startswith("|") else text
    text = text[:-1] if text.endswith("|") and not text.endswith("\\|") else text
    return len(PIPE.split(text))


def lint(text):
    found = []
    raw = re.sub(r"<!--.*?-->", blank, text, flags=re.S).split("\n")
    bare, fence = [], None  # 코드와 주소를 빈칸으로 가린 줄. 코드 블록 안은 None
    for line in raw:
        mark = FENCE.match(line)
        if fence:
            if mark and mark.group(1)[0] == fence[0] and len(mark.group(1)) >= len(fence):
                fence = None
            bare.append(None)
        elif mark:
            fence = mark.group(1)
            bare.append(None)
        else:
            bare.append(LINK.sub(blank, CODE.sub(blank, line)))

    def add(number, kind, message):
        found.append((number + 1, kind, message, raw[number].strip()))

    # 물결표는 한 문단(목록 항목, 인용, 표의 칸) 안에서 짝이 된다.
    blocks, current, quoted = [], [], False
    for number, line in enumerate(bare):
        if line is None or not line.strip():
            blocks, current, quoted = blocks + [current], [], False
            continue
        inside = bool(QUOTE.match(line))
        line = QUOTE.sub("", line) if inside else line
        if BLOCK_START.match(line) or inside != quoted:
            blocks, current = blocks + [current], []
        quoted = inside
        if PIPE.search(line):
            blocks += [current] + [[(number, cell)] for cell in PIPE.split(line)]
            current = []
        else:
            current.append((number, line))
    paired = {}
    for block in blocks + [current]:
        waiting = []  # 아직 닫히지 않은 여는 물결표의 줄
        for number, part in block:
            for match in TILDE.finditer(part):
                before, after = around(part, match)
                opens = not space(after) and (not punct(after) or space(before) or punct(before))
                closes = not space(before) and (not punct(before) or space(after) or punct(after))
                if closes and waiting:
                    paired[waiting.pop()] = paired[number] = True
                elif opens:
                    waiting.append(number)
                    paired.setdefault(number, False)
                elif closes:
                    paired.setdefault(number, False)
    for number, pair in paired.items():
        if pair:
            add(number, "물결표", "같은 문단의 다른 물결표와 짝이 되어 그 사이가 취소선이 된다. `\\~` 로 쓰거나 「6분에서 15분」처럼 푼다")
        else:
            add(number, "물결표", "지금은 그대로 보이지만 같은 문단에 물결표가 더 생기면 취소선이 될 수 있다. `\\~` 로 쓴다")

    for number, line in enumerate(bare):
        if line is None:
            continue
        words = []
        for match in re.finditer(r"_+", line):
            before, after = around(line, match)
            middle = not space(before) and not punct(before) and not space(after) and not punct(after)
            if not middle and not (space(before) and space(after)):
                words.append(re.search(r"\S*$", line[:match.start()]).group(0) + match.group(0) + re.match(r"\S*", line[match.end():]).group(0))
        if words:
            add(number, "밑줄", f"낱말 끝에 닿은 밑줄({', '.join(dict.fromkeys(words))})은 짝이 생기면 기울임이나 굵게가 된다. 백틱으로 감싼다")

        opened = set()
        for match in re.finditer(r"\*+", line):
            before, after = around(line, match)
            size = len(match.group(0))
            if (space(before) or before in "([{\"'") and not space(after) and not punct(after):
                opened.add(size)  # 뜻하고 쓴 강조의 여는 쪽
            elif size in opened and not space(before):
                opened.discard(size)
            elif not space(after) and (not punct(after) or space(before) or punct(before)):
                add(number, "별표", "글자에 붙은 별표는 짝이 생기면 기울임이나 굵게가 된다. 백틱으로 감싼다")
                break

        gone = [match.group(0) for match in TAG.finditer(line)
                if match.group(2).lower() not in ALLOWED and not match.group(3).startswith(":") and "@" not in match.group(3)]
        if gone:
            add(number, "꺾쇠", f"{', '.join(dict.fromkeys(gone))} 은 태그로 읽혀 화면에서 사라진다. 백틱으로 감싼다")

        if "</summary>" in line and not line.split("</summary>")[-1].strip() and number + 1 < len(raw):
            below = raw[number + 1].strip()
            if below and not below.startswith("<"):
                add(number + 1, "summary", "`</summary>` 바로 아래에 빈 줄이 없어 이 줄부터 마크다운이 글자 그대로 나온다. 빈 줄을 넣는다")

    # 표: 머리줄 바로 아래가 구분줄이면 표다. 칸은 백틱을 가리지 않은 원문으로 센다.
    for number in range(len(raw) - 1):
        if bare[number] is None or bare[number + 1] is None:
            continue
        if not PIPE.search(raw[number]) or not DELIMITER.match(raw[number + 1]) or "-" not in raw[number + 1]:
            continue
        head = cells(raw[number])
        if cells(raw[number + 1]) != head:
            add(number + 1, "표", f"머리줄은 {head}칸인데 구분줄은 {cells(raw[number + 1])}칸이라 표로 그려지지 않는다")
            continue
        row = number + 2
        while row < len(raw) and bare[row] is not None and raw[row].strip() and PIPE.search(raw[row]):
            if cells(raw[row]) > head:
                add(row, "표", f"머리줄은 {head}칸인데 이 줄은 {cells(raw[row])}칸이다. 넘친 칸은 버려진다. 값 안의 | 는 백틱 안이어도 `\\|` 로 쓴다")
            row += 1
    return sorted(found)


def main(args):
    if len(args) != 1 or args[0] in ("-h", "--help"):
        print(__doc__)
        return 2
    name = "표준 입력" if args[0] == "-" else args[0]
    try:
        text = sys.stdin.read() if args[0] == "-" else Path(args[0]).read_text(encoding="utf-8")
    except OSError as error:
        print(f"파일을 읽지 못했다: {args[0]} ({error.strerror})", file=sys.stderr)
        return 2
    found = lint(text)
    for number, kind, message, source in found:
        print(f"{name}:{number}: {kind}: {message}")
        print(f"    {source[:110]}")
    print(f"찾은 곳 {len(found)}" if found else "찾은 곳 없음")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
