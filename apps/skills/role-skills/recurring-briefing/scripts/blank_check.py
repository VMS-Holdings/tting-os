#!/usr/bin/env python3
"""글에 비워 둔 자리가 남았는지 찾는다.

    python3 scripts/blank_check.py draft.md report.html

비워 둔 자리는 [빈칸: 무엇을 넣을지] 로 쓴다. 찾지 못한 값을 지어내지 않고 그 자리에 이 표시를 둔 것이다.
파일마다 줄 번호, 넣을 것, 표시의 앞뒤 글을 낸다. 닫는 ] 가 그 줄에 없는 것과 무엇을 넣을지 적지 않은 것도 함께 낸다.
[유력] 이나 [서점 퍼널 소식] 처럼 빈칸: 으로 시작하지 않는 대괄호는 세지 않는다.

종료 코드: 0 남은 자리 없음, 1 남은 자리 있음. 입력이 잘못되면 까닭을 적고 2 로 끝난다.
"""
import argparse
import re
import sys
from pathlib import Path

MARK = re.compile(r"\[\s*빈칸(?=\s*[:\]]|\s|$)\s*:?")
AROUND = 40     # 표시의 앞뒤로 보일 글자 수


def fail(message):
    print(f"blank_check: {message}", file=sys.stderr)
    sys.exit(2)


def blanks(text):
    """(줄 번호, 넣을 것, 걸린 것, 앞뒤 글) 을 낸다."""
    for number, line in enumerate(text.splitlines(), 1):
        for match in MARK.finditer(line):
            rest = line[match.end():]
            end = rest.find("]")
            what = " ".join((rest if end < 0 else rest[:end]).split())
            note = "닫는 ] 가 이 줄에 없다" if end < 0 else "" if what else "무엇을 넣을지 적지 않았다"
            stop = len(line) if end < 0 else match.end() + end + 1
            around = line[max(0, match.start() - AROUND):stop + AROUND]
            yield number, what[:AROUND * 2] or "-", note or "-", " ".join(around.split())


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("files", nargs="+", help="보내기 전의 글 파일. 여러 개를 줄 수 있다")
    args = parser.parse_args()
    rows, holed = [], 0
    for path in args.files:
        try:
            text = Path(path).read_text(encoding="utf-8-sig")
        except (OSError, UnicodeDecodeError) as error:
            fail(f"{path}: 읽지 못했다: {error}")
        found = [(path, *blank) for blank in blanks(text)]
        holed += bool(found)
        rows += found
    if not rows:
        print(f"남은 자리 없음 (파일 {len(args.files)}개)")
        sys.exit(0)
    print("| 파일 | 줄 | 넣을 것 | 걸린 것 | 앞뒤 글 |")
    print("|---|---|---|---|---|")
    for row in rows:
        print("| " + " | ".join(str(value).replace("|", "/") for value in row) + " |")
    print(f"\n남은 자리 {len(rows)}곳 (파일 {len(args.files)}개 가운데 {holed}개)")
    sys.exit(1)


if __name__ == "__main__":
    main()
