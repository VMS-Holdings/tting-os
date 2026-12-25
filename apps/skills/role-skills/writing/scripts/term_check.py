#!/usr/bin/env python3
"""용어집 표를 규칙으로 읽어 글에 남은 쓰지 않는 말을 찾고, 그 규칙을 시험 문장으로 시험한다.

    python3 scripts/term_check.py check <용어집> <글 파일>...   글 파일 자리에 - 를 쓰면 표준 입력
    python3 scripts/term_check.py test <용어집>                 시험 표의 문장으로 규칙을 시험

용어집에서 머리글이 아래와 같은 표를 읽는다. 머리글의 띄어쓰기는 달라도 된다.
    | 쓰는 말 | 쓰지 않는 말 | 메모 |              낱말 표. 쓰지 않는 말을 쉼표로 나눠 하나씩 찾는다
    | 쓰는 말 | 쓰지 않는 패턴 | 이름 | 메모 |     패턴 표. 백틱 안의 정규식으로 찾는다
    | 이럴 때 | 쓰는 말 | 쓰지 않는 말 |           문맥 표. 줄 수만 세고 찾지 않는다
    | 이름 | 걸려야 할 문장 | 지나가야 할 문장 |   시험 표. test 가 쓴다

낱말은 띄어쓰기와 영문 대소문자를 가리지 않고 찾고, 같은 줄의 쓰는 말 안에 든 글자는 잡지 않는다.
글에서 코드 블록, > 인용 줄, 백틱 안, 주소는 보지 않는다. .html 파일은 태그와 code, pre, style,
script 안도 보지 않는다. 표준 입력은 HTML 로 보지 않는다.
test 는 두 줄에 겹친 쓰지 않는 말, 다른 줄의 규칙에 걸리는 쓰는 말, 머리글이 달라 읽지 않은 표도
실패로 낸다.

종료 코드: 0 걸린 곳이 없거나 시험 통과, 1 걸린 곳이 있거나 시험 실패, 2 사용법, 파일, 용어집 오류.
"""
import re
import sys
from collections import namedtuple
from pathlib import Path

HEADERS = {
    ("쓰는말", "쓰지않는말", "메모"): "낱말",
    ("쓰는말", "쓰지않는패턴", "이름", "메모"): "패턴",
    ("이럴때", "쓰는말", "쓰지않는말"): "문맥",
    ("이름", "걸려야할문장", "지나가야할문장"): "시험",
}
OURS = re.compile(r"쓰는말|쓰지않는|이럴때|걸려야할|지나가야할")
FENCES = ("```", "~~~")
INLINE = re.compile(r"`[^`]*`|https?://\S+")
HTML_BLOCK = re.compile(r"<(code|pre|style|script)\b[^>]*>.*?</\1\s*>", re.S | re.I)
HTML_TAG = re.compile(r"<[^>]+>")

Rule = namedtuple("Rule", "name regex keep do memo row kind")
Glossary = namedtuple("Glossary", "rules cases rows unread advised")


class GlossaryError(Exception):
    pass


def blank(match):
    return re.sub(r"[^\n]", " ", match.group(0))


def outside_fences(text):
    """코드 블록 밖의 (줄 번호, 줄)."""
    fence = None
    for number, line in enumerate(text.splitlines(), 1):
        head = line.lstrip()
        if head.startswith(FENCES):
            fence = None if fence == head[:3] else fence or head[:3]
        elif not fence:
            yield number, line


def prose_lines(text, html=False):
    """점검할 (줄 번호, 줄). 인용 줄은 빼고, 백틱 안과 주소는 같은 길이의 빈칸으로 바꾼다."""
    if html:
        text = HTML_TAG.sub(blank, HTML_BLOCK.sub(blank, text))
    for number, line in outside_fences(text):
        if not line.lstrip().startswith(">"):
            yield number, INLINE.sub(blank, line)


def cells_of(line):
    row = line.strip().removeprefix("|")
    if row.endswith("|") and not row.endswith("\\|"):
        row = row[:-1]
    return [cell.strip().replace("\\|", "|") for cell in re.split(r"(?<!\\)\|", row)]


def read_tables(text):
    """(표 종류, 줄 번호, 칸 목록). 머리글이 네 표와 다른 표는 건너뛰고, 닮았는데 다른 머리글은 따로 알린다."""
    kind, last = None, 0
    for number, line in outside_fences(text):
        in_table = line.strip().startswith("|")
        if number != last + 1 or not in_table:
            kind = None
        last = number
        if not in_table:
            continue
        cells = cells_of(line)
        squeezed = tuple(re.sub(r"\s", "", cell) for cell in cells)
        if squeezed in HEADERS:
            kind = HEADERS[squeezed]
        elif kind is None:
            kind = ""
            if any(OURS.search(cell) for cell in squeezed):
                yield "읽지 않음", number, cells
        elif kind and not all(set(cell) <= set("-: ") for cell in cells):
            yield kind, number, cells


def split_terms(cell):
    """쉼표로 나눈 말. 숫자 사이의 쉼표(3,000원)는 나누지 않는다."""
    return [term.strip() for term in re.split(r"(?<!\d),|,(?!\d)", cell) if term.strip()]


def term_regex(term, loose):
    """낱말 하나를 찾는 정규식. loose 면 글자 사이의 띄어쓰기를 가리지 않는다."""
    body = r"\s*".join(re.escape(ch) for ch in term if not ch.isspace()) if loose else re.escape(term)
    if re.match(r"[A-Za-z0-9]", term):
        body = r"(?<![A-Za-z0-9_])" + body
    if re.search(r"[A-Za-z0-9]$", term):
        body += r"(?![A-Za-z0-9_])"
    return re.compile(body, re.I)


def load(path):
    rules, cases, unread, advised = [], [], [], []
    rows = {"낱말": 0, "패턴": 0, "문맥": 0, "시험": 0}
    for kind, number, cells in read_tables(path.read_text(encoding="utf-8-sig")):
        if kind == "읽지 않음":
            unread.append((number, "| " + " | ".join(cells) + " |"))
            continue
        rows[kind] += 1
        cells += [""] * 4
        if kind != "시험":
            advised += [(number, term) for term in split_terms(cells[kind == "문맥"])]
        if kind == "낱말":
            keep = tuple(term_regex(term, loose=False) for term in split_terms(cells[0]))
            rules += [Rule(term, term_regex(term, loose=True), keep, cells[0], cells[2], number, kind)
                      for term in split_terms(cells[1])]
        elif kind == "패턴":
            source = cells[1].strip("` ")
            try:
                regex = re.compile(source, re.I)
            except re.error as error:
                raise GlossaryError(f"{number}행의 패턴을 읽지 못했다: {error}")
            if regex.search(""):
                raise GlossaryError(f"{number}행의 패턴은 빈 글에도 걸린다")
            rules.append(Rule(cells[2] or source, regex, (), cells[0], cells[3], number, kind))
        elif kind == "시험":
            must_hit, must_pass = (None if cell in ("", "-") else cell for cell in cells[1:3])
            cases.append((number, cells[0], must_hit, must_pass))
    if not rules:
        raise GlossaryError("규칙을 하나도 읽지 못했다. 낱말 표와 패턴 표의 머리글을 본다")
    return Glossary(rules, cases, rows, unread, advised)


def find(lines, rules):
    """(줄 번호, 규칙, 걸린 글). 한 줄에서 규칙 하나는 한 번만 낸다. 같은 줄의 쓰는 말 안에 든 것은 건너뛴다."""
    for number, line in lines:
        kept = {}
        for rule in rules:
            if rule.keep not in kept:
                kept[rule.keep] = [match.span() for regex in rule.keep for match in regex.finditer(line)]
            for match in rule.regex.finditer(line):
                if not any(start <= match.start() and match.end() <= end for start, end in kept[rule.keep]):
                    yield number, rule, " ".join(match.group(0).split())
                    break


def count_words(rules):
    return sum(rule.kind == "낱말" for rule in rules)


def check(glossary, path, names):
    if glossary.unread:
        rows = ", ".join(f"{number}행 {header}" for number, header in glossary.unread)
        raise GlossaryError(f"머리글이 달라 읽지 않은 표가 있다: {rows}. 읽는 머리글은 --help 에 있다")
    hits = 0
    for name in names:
        if name == "-":
            label, text = "stdin", sys.stdin.read()
        elif Path(name).resolve() == path.resolve():
            print(f"{name}: 용어집이라 건너뛴다", file=sys.stderr)
            continue
        else:
            label, text = name, Path(name).read_text(encoding="utf-8-sig")
        html = name.lower().endswith((".html", ".htm"))
        for number, rule, found in find(prose_lines(text, html), glossary.rules):
            advice = f" → {rule.do}" if rule.do else ""
            memo = f" · {rule.memo}" if rule.memo else ""
            print(f"{label}:{number}: [{rule.name}] 「{found}」{advice}{memo}")
            hits += 1
    words = count_words(glossary.rules)
    print(f"걸린 곳 {hits}건 (낱말 {words}개, 패턴 {len(glossary.rules) - words}개로 점검)")
    return 1 if hits else 0


def squeeze(text):
    return re.sub(r"\s", "", text).casefold()


def test(glossary):
    rules, rows = glossary.rules, glossary.rows
    names = {rule.name for rule in rules}
    failures = [f"{number}행: 머리글이 달라 읽지 않은 표 {header}" for number, header in glossary.unread]
    sentences, covered = 0, {}

    def caught(sentence):
        return sorted({rule.name for _, rule, _ in find(prose_lines(sentence), rules)})

    for number, name, must_hit, must_pass in glossary.cases:
        if name not in names:
            failures.append(f"{number}행: 용어집에 없는 이름 [{name}]")
            continue
        if must_hit:
            sentences += 1
            covered.setdefault(name, set()).add("걸려야 할 문장")
            if name not in caught(must_hit):
                failures.append(f"{number}행: 걸려야 하는데 지나갔다 [{name}] 「{must_hit}」")
        if must_pass:
            sentences += 1
            covered.setdefault(name, set()).add("지나가야 할 문장")
            got = caught(must_pass)
            if got:
                failures.append(f"{number}행: 지나가야 하는데 걸렸다 [{', '.join(got)}] 「{must_pass}」")

    first_row, clashes = {}, {}
    for rule in rules:
        row = first_row.setdefault(squeeze(rule.name), rule.row)
        if row != rule.row:
            failures.append(f"{rule.row}행 [{rule.name}]: {row}행에도 있다. 한 줄로 합친다")
    for row, term in glossary.advised:
        for _, rule, _ in find([(row, term)], rules):
            clashes.setdefault((term.casefold(), rule.row, rule.name), (row, term))
    failures += [f"{row}행 쓰는 말 「{term}」: {rule_row}행의 [{name}] 에 걸린다. 한쪽을 고친다"
                 for (_, rule_row, name), (row, term) in clashes.items()]

    notes = [f"{rule.row}행 [{rule.name}]: {kind}이 없다" for rule in rules if rule.kind == "패턴"
             for kind in ("걸려야 할 문장", "지나가야 할 문장") if kind not in covered.get(rule.name, ())]

    print(f"용어집: 낱말 표 {rows['낱말']}줄(쓰지 않는 말 {count_words(rules)}개), 패턴 표 {rows['패턴']}줄, "
          f"문맥 표 {rows['문맥']}줄(찾지 않음), 시험 표 {rows['시험']}줄")
    print(f"시험 문장 {sentences}개, 실패 {len(failures)}건")
    for line in failures:
        print(f"  실패 {line}")
    if notes:
        print("살펴볼 것: 시험 문장이 모자란 패턴 줄")
        for line in notes:
            print(f"  {line}")
    print("결과: 실패" if failures else "결과: 통과")
    return 1 if failures else 0


def main(args):
    if args[:1] in (["-h"], ["--help"]):
        print(__doc__.strip())
        return 0
    if len(args) < 2 or args[0] not in ("check", "test") or (args[0] == "check") != (len(args) > 2):
        print(__doc__.strip(), file=sys.stderr)
        return 2
    path = Path(args[1])
    try:
        glossary = load(path)
        return test(glossary) if args[0] == "test" else check(glossary, path, args[2:])
    except GlossaryError as error:
        print(f"용어집 오류: {error}", file=sys.stderr)
    except (OSError, UnicodeDecodeError) as error:
        print(f"파일을 읽지 못했다: {error}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
