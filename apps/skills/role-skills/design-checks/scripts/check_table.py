#!/usr/bin/env python3
"""대응표가 요구사항 문서의 줄을 그대로, 빠짐없이 옮겼는지 본다.

    python3 check_table.py 요구사항.md 대응표.md

대응표는 `# | 요구사항 (원문) | 화면 | 요소 | 판정 | 비고` 열을 가진 마크다운 표다.
「표 오류」는 문서에 없는 인용(줄였거나 바꿔 쓴 것), 네 값이 아닌 판정, 비고가 빈 「다르게 그림」과 「화면 없음」,
화면이 빈 「있음」과 「다르게 그림」, 겹친 번호다. 하나라도 있으면 1 로 끝난다.
「볼 것」은 어느 인용에도 들지 않은 문서의 줄이다. 요구사항이면 행을 더하고, 배경 설명이나 메모라서 세지 않은 줄이면 그대로 둔다.
마지막에 판정별 행 수와 「빠짐」 행의 번호를 낸다.
"""
import difflib
import re
import sys
from pathlib import Path

VERDICTS = ("있음", "다르게 그림", "화면 없음", "빠짐")
COLUMNS = {"번호": ("#", "번호"), "원문": ("요구사항",), "화면": ("화면",), "판정": ("판정",), "비고": ("비고",)}
CURLY = str.maketrans("“”‘’", "\"\"''")


def plain(text):
    """견줄 수 있게 마크다운 기호와 빈칸 차이를 지운다."""
    text = re.sub(r"<br\s*/?>", " ", text.replace("\\|", "|"))
    return " ".join(re.sub(r"[*_~`|]+", " ", text.translate(CURLY)).split())


def cells(line):
    line = line.strip()
    line = line[1:] if line.startswith("|") else line
    line = line[:-1] if line.endswith("|") and not line.endswith("\\|") else line
    return [cell.strip() for cell in re.split(r"(?<!\\)\|", line)]


def read_table(text):
    """머리줄에 「요구사항」과 「판정」이 있는 표의 행을 모은다."""
    rows, where = [], None
    for line in text.splitlines():
        if not line.strip().startswith("|"):
            where = None
            continue
        row = cells(line)
        if any("판정" in cell for cell in row) and any("요구사항" in cell for cell in row):
            where = {key: next((i for i, cell in enumerate(row) if cell.startswith(names)), None) for key, names in COLUMNS.items()}
        elif where and not re.fullmatch(r"[\s:|-]+", line):
            rows.append({key: row[i] if i is not None and i < len(row) else "" for key, i in where.items()})
    return rows


def doc_lines(text):
    """요구사항일 수 있는 줄만 남긴다. 제목, 표의 머리줄과 구분줄, 코드 울타리는 뺀다."""
    lines, kept = text.splitlines(), []
    for number, line in enumerate(lines, 1):
        following = lines[number] if number < len(lines) else ""
        if re.match(r"\s*(#{1,6}\s|```|<!--)", line) or re.fullmatch(r"[\s:|-]*", line):
            continue
        if line.strip().startswith("|") and re.fullmatch(r"[\s:|-]+", following) and "-" in following:
            continue
        content = plain(re.sub(r"^\s*(?:[-*+>]|\d+[.)])\s+(?:\[[ xX]\]\s+)?", "", line))
        if len(content) >= 5:
            kept.append((number, content))
    return kept


def main(argv):
    if len(argv) != 2:
        print(__doc__)
        return 2
    doc = Path(argv[0]).read_text(encoding="utf-8")
    rows = read_table(Path(argv[1]).read_text(encoding="utf-8"))
    if not rows:
        print("대응표를 찾지 못했다. 머리줄에 「요구사항 (원문)」과 「판정」 열이 있는 마크다운 표여야 한다.")
        return 2
    whole, lines = plain(doc), doc_lines(doc)
    fixes, quotes, seen = [], [], set()
    for index, row in enumerate(rows, 1):
        tag = f"#{row['번호']}" if row["번호"] else f"{index}번째 행"
        quote = plain(re.sub(r"^[\"“”'‘’]|[\"“”'‘’]$", "", row["원문"].strip()))
        quotes.append(quote)
        if row["번호"] and row["번호"] in seen:
            fixes.append(f"겹친 번호    {tag}")
        seen.add(row["번호"])
        if not quote or quote not in whole:
            near = difflib.get_close_matches(quote, [content for _, content in lines], n=1, cutoff=0.4)
            fixes.append(f"원문과 다름  {tag} 「{quote[:60]}」" + (f"\n{'':22}가장 가까운 줄: 「{near[0][:80]}」" if near else ""))
        if row["판정"] not in VERDICTS:
            fixes.append(f"판정 값      {tag} 「{row['판정']}」 은 {', '.join(VERDICTS)} 가운데 하나가 아니다")
        if row["판정"] in ("다르게 그림", "화면 없음") and not row["비고"]:
            fixes.append(f"비고 빔      {tag} 「{row['판정']}」 인데 다른 점이나 까닭이 비고에 없다")
        if row["판정"] in ("있음", "다르게 그림") and not row["화면"]:
            fixes.append(f"화면 빔      {tag} 「{row['판정']}」 인데 어느 화면인지 비었다")
    looks = [f"대응표에 없는 줄  {number}번째 줄 「{content[:70]}」" for number, content in lines
             if not any(quote and (quote in content or content in quote) for quote in quotes)]

    counts = ", ".join(f"{verdict} {sum(row['판정'] == verdict for row in rows)}" for verdict in VERDICTS)
    print(f"대응표 {len(rows)}행: {counts}")
    for line in fixes:
        print(f"  표 오류  {line}")
    for line in looks:
        print(f"  볼 것    {line}")
    missing = [f"#{row['번호']}" if row["번호"] else f"{index}번째 행" for index, row in enumerate(rows, 1) if row["판정"] == "빠짐"]
    print(f"빠짐 {len(missing)}행" + (f": {', '.join(missing)}" if missing else ""))
    print(f"표 오류 {len(fixes)}건, 볼 것 {len(looks)}건")
    return 1 if fixes else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
