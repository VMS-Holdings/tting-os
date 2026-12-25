#!/usr/bin/env python3
"""에이전트가 쓴 초안과 사람이 고친 판을 견주어, 바뀐 곳을 표로 낸다.

    python3 edit_diff.py <초안 파일> <고친 판 파일> [--html] [--ignore 정규식]... [--width 400]

글은 문장 단위로 견주고, 한 문단에서 잇달아 더하거나 뺀 문장은 한 줄로 묶는다.
표 행은 글과 따로 견준다. 줄이 많은 표가 글의 차이를 가리지 않게 하려는 것이다.
바뀐 곳이 표현 수정인지 내용 수정인지는 가르지 않는다. 그 판단은 표를 읽는 쪽이 한다.

종류는 넷이다. 바뀜(닮은 문장의 전과 후), 다시 씀(같은 자리에서 빼고 닮지 않은 글을 넣음), 더함, 뺌.

  --html     HTML 로 저장한 글이면 태그를 걷고 견준다
  --ignore   읽을 때마다 바뀌는 글(조회 시각 등)을 정규식으로 지우고 견준다. 여러 번 쓸 수 있다
  --width    칸 하나에 보일 글자 수. 0 이면 자르지 않는다
"""
import argparse
import html
import re
from difflib import SequenceMatcher
from pathlib import Path

PAIR = 0.5         # 두 문장을 한 문장의 전과 후로 볼 닮음의 아래 끝
BIG = 40000        # 바뀐 구간이 이보다 크면(전 문장 수 x 후 문장 수) 짝을 찾지 않고 뺌과 더함으로 둔다
BROKEN = "\ufffd"  # 읽을 때 깨진 글자
HEADING = re.compile(r"^#{1,6}\s+(.*?)\s*#*$")
FENCE = re.compile(r"^(```|~~~)")
LIST_ITEM = re.compile(r"^(?:[-*+]|\d+[.)])\s+")
TABLE_RULE = re.compile(r"^\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)*\|?$")
SENTENCE_END = re.compile(r"(?<=[.?!。])\s+")
KINDS = ("바뀜", "다시 씀", "더함", "뺌")
COLUMNS = "| 번호 | 종류 | 절 | 고치기 전 | 고친 뒤 | 바뀐 말 | 표시 |\n|---|---|---|---|---|---|---|"


def strip_html(text):
    text = re.sub(r"(?is)<(style|script)\b.*?</\1>", " ", text)
    text = re.sub(r"(?i)<h([1-6])\b[^>]*>", lambda m: "\n" + "#" * int(m.group(1)) + " ", text)
    text = re.sub(r"(?i)<br\s*/?>|</(p|li|h[1-6]|div|tr|td|th|blockquote|pre)>", "\n", text)
    return html.unescape(re.sub(r"<[^>]+>", " ", text))


def units(text):
    """글을 (문장, 절, 문단 번호) 목록과 (표 행, 절, 줄 번호) 목록으로 나눈다."""
    prose, rows = [], []
    heading, para, fenced = "", 0, False
    for number, raw in enumerate(text.splitlines()):
        line = re.sub(r"\s+", " ", raw).strip()
        if FENCE.match(line):
            fenced, para = not fenced, para + 1
        elif not line:
            para += 1
        elif fenced:
            prose.append((line, heading, para))
        elif HEADING.match(line):
            heading = HEADING.match(line).group(1)
            prose.append((line, heading, para + 1))
            para += 2
        elif line.startswith("|"):
            if not TABLE_RULE.match(line):
                rows.append((" / ".join(c.strip() for c in line.strip("|").split("|")), heading, number))
        else:
            if LIST_ITEM.match(line):
                para += 1
            prose.extend((sentence, heading, para) for sentence in SENTENCE_END.split(line) if sentence)
    return prose, rows


def likeness(a, b):
    matcher = SequenceMatcher(None, a, b, autojunk=False)
    if matcher.real_quick_ratio() < PAIR or matcher.quick_ratio() < PAIR:
        return 0.0
    value = matcher.ratio()
    return value if value >= PAIR else 0.0


def align(old, new):
    """바뀐 구간에서 닮은 문장끼리 순서를 지켜 짝짓는다. 짝이 없으면 (i, None) 이나 (None, j) 로 남는다."""
    n, m = len(old), len(new)
    if not n or not m or n * m > BIG:
        return [(i, None) for i in range(n)] + [(None, j) for j in range(m)]
    score = [[likeness(a, b) for b in new] for a in old]
    best = [[0.0] * (m + 1) for _ in range(n + 1)]
    for i in range(n - 1, -1, -1):
        for j in range(m - 1, -1, -1):
            paired = score[i][j] + best[i + 1][j + 1] if score[i][j] else 0.0
            best[i][j] = max(best[i + 1][j], best[i][j + 1], paired)
    pairs, i, j = [], 0, 0
    while i < n and j < m:
        if score[i][j] and best[i][j] == score[i][j] + best[i + 1][j + 1]:
            pairs.append((i, j))
            i, j = i + 1, j + 1
        elif best[i][j] == best[i + 1][j]:
            pairs.append((i, None))
            i += 1
        else:
            pairs.append((None, j))
            j += 1
    return pairs + [(k, None) for k in range(i, n)] + [(None, k) for k in range(j, m)]


def compare(old, new):
    """바뀐 곳을 {종류, 절, 문단, 전, 후} 로 순서대로 낸다."""
    lines = []
    old_text, new_text = [u[0] for u in old], [u[0] for u in new]
    for op, i1, i2, j1, j2 in SequenceMatcher(None, old_text, new_text, autojunk=False).get_opcodes():
        if op == "equal":
            continue
        start = len(lines)
        paired = (i2 - i1) * (j2 - j1) <= BIG
        for i, j in align(old_text[i1:i2], new_text[j1:j2]):
            a = old[i1 + i] if i is not None else None
            b = new[j1 + j] if j is not None else None
            kind = "바뀜" if a and b else ("뺌" if a else "더함")
            text, heading, para = b or a
            last = lines[-1] if len(lines) > start else None
            if last and kind != "바뀜" and last["kind"] == kind and last["para"] == para:
                last["before" if a else "after"] += " " + text
            elif paired and last and kind == "더함" and last["kind"] == "뺌":
                last.update(kind="다시 씀", heading=heading, para=para, after=text)
            elif paired and last and kind == "더함" and last["kind"] == "다시 씀" and last["para"] == para:
                last["after"] += " " + text
            else:
                lines.append({"kind": kind, "heading": heading, "para": para,
                              "before": a[0] if a else "", "after": b[0] if b else ""})
    return lines


def changed_words(before, after):
    a, b = before.split(), after.split()
    parts = []
    for op, i1, i2, j1, j2 in SequenceMatcher(None, a, b, autojunk=False).get_opcodes():
        if op != "equal":
            parts.append(f"{' '.join(a[i1:i2]) or '(없음)'} → {' '.join(b[j1:j2]) or '(없음)'}")
    return "; ".join(parts)


def cell(text, width):
    text = text.replace("|", "\\|")
    if width and len(text) > width:
        return f"{text[:width]} …(모두 {len(text)}자)"
    return text


def table(lines, first, width):
    out = [COLUMNS]
    for number, line in enumerate(lines, first):
        words = changed_words(line["before"], line["after"]) if line["kind"] == "바뀜" else ""
        mark = "깨진 글자" if BROKEN in line["before"] + line["after"] else ""
        cells = [str(number), line["kind"], line["heading"], line["before"], line["after"], words, mark]
        out.append("| " + " | ".join(cell(c, width) for c in cells) + " |")
    return "\n".join(out)


def count(lines):
    return ", ".join(f"{kind} {sum(line['kind'] == kind for line in lines)}" for kind in KINDS)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("draft", help="에이전트가 올린 직후에 저장한 초안")
    parser.add_argument("edited", help="같은 방법으로 다시 읽은 지금 판")
    parser.add_argument("--html", action="store_true")
    parser.add_argument("--ignore", action="append", default=[], metavar="정규식")
    parser.add_argument("--width", type=int, default=400)
    args = parser.parse_args()
    try:
        ignore = [re.compile(pattern) for pattern in args.ignore]
    except re.error as error:
        parser.error(f"--ignore 의 정규식을 읽지 못했다: {error}")

    sides = []
    for path in (args.draft, args.edited):
        try:
            text = Path(path).read_text(encoding="utf-8", errors="replace")
        except OSError as error:
            parser.error(f"파일을 읽지 못했다: {path} ({error.strerror})")
        if args.html:
            text = strip_html(text)
        for pattern in ignore:
            text = pattern.sub("", text)
        sides.append(units(text))
    (old_prose, old_rows), (new_prose, new_rows) = sides
    prose, rows = compare(old_prose, new_prose), compare(old_rows, new_rows)
    if not prose and not rows:
        print("변경 없음")
        return
    broken = sum(BROKEN in line["before"] + line["after"] for line in prose + rows)
    print(f"초안 문장 {len(old_prose)}개, 표 행 {len(old_rows)}개 → 고친 판 문장 {len(new_prose)}개, 표 행 {len(new_rows)}개")
    print(f"글: {count(prose)} / 표 행: {count(rows)} / 깨진 글자가 든 줄 {broken}")
    if prose:
        print("\n## 글\n\n" + table(prose, 1, args.width))
    if rows:
        print("\n## 표 행\n\n" + table(rows, len(prose) + 1, args.width))


if __name__ == "__main__":
    main()
