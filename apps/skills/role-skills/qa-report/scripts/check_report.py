#!/usr/bin/env python3
"""QA 보고 문서(HTML)의 숫자, 배지, 순서가 판정 카드와 맞는지 본다.

    python3 check_report.py 문서.html

보는 것
  판정 칸      위쪽 숫자 칸이 판정 카드를 센 값과 같은지
  케이스 배지  케이스의 판정이 그 안의 카드 가운데 가장 무거운 판정인지, 배지 글자가 같은지
  케이스 순서  판정이 무거운 케이스가 위에 있는지
  명세 항목    S 번호가 문서에 한 번씩만 나오는지 (data-mode="spec")
  판정의 줄    판정마다 있어야 하는 줄(담당, 선택지와 추천, 이유와 확인할 사람 등)이 있는지
  낱말         명세 없이 한 QA(data-mode="simple")에 「명세」라는 말이 없는지
  그 밖        채우지 않은 {자리}, 겹친 id, 없는 그림 파일, 문서가 쓰지 않는 그림 파일

채우지 않은 자리는 한글이 든 {…} 로 찾는다. 앱의 문구에 든 {이름} 처럼 글자 그대로 보일 중괄호는
<code> 안에 쓰면 넘어간다.

어긋난 곳이 있으면 1 로 끝난다. 맞으면 보고 첫 줄에 쓸 판정 개수를 낸다.
화면이 깨지는지는 보지 못한다. 넓은 폭과 폰 폭(360px)으로 열어 눈으로 본다.
"""
import os
import re
import sys
from html.parser import HTMLParser
from pathlib import Path

# 무거운 판정부터. 케이스의 배지와 순서는 이 차례를 따른다.
ORDER = {
    "spec": ["명세와 다름", "결정 필요", "확인 전", "통과", "결정됨"],
    "simple": ["문제 있음", "확인 전", "통과"],
}
NEED = {
    "spec": {"명세와 다름": ["실제", "명세", "근거", "담당"], "결정 필요": ["선택지", "추천"], "결정됨": ["결정"],
             "통과": ["실제", "명세"], "확인 전": ["이유", "확인할 사람"]},
    "simple": {"문제 있음": ["실제", "근거", "담당"], "통과": ["실제"], "확인 전": ["이유", "확인할 사람"]},
}
VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"}
HOLE = re.compile(r"\{[^{}<>]*[가-힣][^{}<>]*\}")
REMOTE = re.compile(r"^(?:[a-z][a-z0-9+.-]*:|//|#)", re.I)


class Report(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.stack, self.found = [], []
        self.mode, self.cases, self.items = None, [], []
        self.counts, self.ids, self.media = {}, {}, []

    def note(self, message, line=None):
        self.found.append((line or self.getpos()[0], message))

    def inside(self, kind):
        for node in reversed(self.stack):
            if node["kind"] == kind:
                return node
        return None

    def handle_starttag(self, tag, attrs):
        attrs = {key: value or "" for key, value in attrs}
        line = self.getpos()[0]
        classes = attrs.get("class", "").split()
        node = {"tag": tag, "kind": None, "line": line}
        for key, value in attrs.items():
            if HOLE.search(value):
                self.note(f"채우지 않은 자리: {key}=\"{value[:60]}\"", line)
        if attrs.get("id"):
            self.ids.setdefault(attrs["id"], []).append(line)
        if tag == "body":
            self.mode = attrs.get("data-mode")
        if tag in ("img", "video", "source") and attrs.get("src"):
            self.media.append((attrs["src"], line))
        if tag in ("style", "script"):
            node["kind"] = "skip"
        elif tag == "code":
            node["kind"] = "literal"
        elif "case" in classes and tag == "details":
            node.update(kind="case", verdict=attrs.get("data-verdict"), chip="", items=[], name=attrs.get("id") or f"{line}번째 줄")
            self.cases.append(node)
        elif "item" in classes:
            node.update(kind="item", verdict=attrs.get("data-verdict"), chip="", spec=attrs.get("data-spec"), keys=[],
                        name=attrs.get("data-spec") or attrs.get("id") or f"{line}번째 줄")
            self.items.append(node)
            case = self.inside("case")
            if case:
                case["items"].append(node)
            else:
                self.note("케이스 밖에 있는 판정 카드다. 카드는 그 항목을 확인한 케이스 안에 둔다", line)
        elif "chip" in classes:
            node.update(kind="chip", owner=self.inside("item") or self.inside("case"))
        elif "k" in classes:
            node.update(kind="k", text="")
        elif "data-count" in attrs:
            node.update(kind="count", verdict=attrs["data-count"], text="")
        if tag not in VOID:
            self.stack.append(node)

    def handle_endtag(self, tag):
        for index in range(len(self.stack) - 1, -1, -1):
            if self.stack[index]["tag"] != tag:
                continue
            for node in self.stack[index:]:
                if node["kind"] == "k" and self.inside("item"):
                    self.inside("item")["keys"].append(node["text"].strip())
                if node["kind"] == "count":
                    self.counts.setdefault(node["verdict"], []).append((node["text"].strip(), node["line"]))
            del self.stack[index:]
            return

    def handle_data(self, data):
        if self.inside("skip"):
            return
        line = self.getpos()[0]
        if not self.inside("literal"):
            for hole in HOLE.findall(data):
                self.note(f"채우지 않은 자리: {hole[:60]}", line)
        if self.mode == "simple" and "명세" in data:
            self.note("명세 없이 한 QA 인데 「명세」라는 말이 있다. 기준을 받은 적이 없으므로 쓰지 않는다", line)
        top = self.stack[-1] if self.stack else None
        chip = self.inside("chip")
        if chip and chip["owner"]:
            chip["owner"]["chip"] += data
        elif top and top["kind"] in ("k", "count"):
            top["text"] += data


def check(path):
    page = Report()
    page.feed(path.read_text(encoding="utf-8"))
    page.close()
    note = page.note
    if page.mode not in ORDER:
        note(f"<body> 의 data-mode 가 spec 도 simple 도 아니다(지금 값: {page.mode or '없음'}). 명세와 대조했으면 spec, 명세 없이 했으면 simple 로 적는다", 1)
        return page, {}
    order = ORDER[page.mode]

    for name, lines in page.ids.items():
        if len(lines) > 1:
            note(f"id \"{name}\" 가 {len(lines)}번 나온다({', '.join(map(str, lines))}번째 줄). 댓글이 붙는 자리라 하나씩이어야 한다", lines[1])

    tally = {verdict: 0 for verdict in order}
    for item in page.items:
        if item["verdict"] not in order:
            note(f"카드 {item['name']}: 판정 「{item['verdict']}」은 이 문서에 쓸 수 없다. {', '.join(order)} 가운데 하나다", item["line"])
            continue
        tally[item["verdict"]] += 1
        if item["chip"].strip() != item["verdict"]:
            note(f"카드 {item['name']}: 배지 글자(「{item['chip'].strip()}」)와 판정(「{item['verdict']}」)이 다르다", item["line"])
        missing = [key for key in NEED[page.mode][item["verdict"]] if key not in item["keys"]]
        if missing:
            note(f"카드 {item['name']}: 「{item['verdict']}」에 있어야 하는 줄이 없다: {', '.join(missing)}", item["line"])
    if page.mode == "spec":
        seen = {}
        for item in page.items:
            if not re.fullmatch(r"S\d+", item["spec"] or ""):
                note(f"카드 {item['name']}: data-spec 에 명세 항목 번호(S1, S2 …)가 없다", item["line"])
            elif item["spec"] in seen:
                note(f"명세 항목 {item['spec']}: 두 번 나온다({seen[item['spec']]}번째 줄에도 있다). 한 항목은 한 케이스에만 둔다", item["line"])
            else:
                seen[item["spec"]] = item["line"]

    for verdict in order:
        cells = page.counts.get(verdict, [])
        if len(cells) != 1:
            note(f"판정 칸 「{verdict}」: {len(cells)}개 있다. 하나씩 둔다", cells[1][1] if cells else 1)
        elif cells[0][0] != str(tally[verdict]):
            note(f"판정 칸 「{verdict}」: 적힌 값은 {cells[0][0]} 인데 카드는 {tally[verdict]}장이다", cells[0][1])
    for verdict in page.counts:
        if verdict not in order:
            note(f"판정 칸 「{verdict}」: 이 문서(data-mode=\"{page.mode}\")에 없는 판정이다", page.counts[verdict][0][1])

    last = 0
    for case in page.cases:
        ranks = [order.index(item["verdict"]) for item in case["items"] if item["verdict"] in order]
        if not case["items"]:
            note(f"케이스 {case['name']}: 판정 카드가 없다", case["line"])
        if not ranks:
            continue
        heavy = order[min(ranks)]
        if case["verdict"] != heavy:
            note(f"케이스 {case['name']}: 판정은 「{case['verdict']}」인데 카드 가운데 가장 무거운 것은 「{heavy}」다", case["line"])
        if case["chip"].strip() != (case["verdict"] or ""):
            note(f"케이스 {case['name']}: 배지 글자(「{case['chip'].strip()}」)와 판정(「{case['verdict']}」)이 다르다", case["line"])
        if min(ranks) < last:
            note(f"케이스 {case['name']}: 「{heavy}」인데 더 가벼운 케이스보다 아래에 있다. 판정이 무거운 케이스부터 놓는다", case["line"])
        last = max(last, min(ranks))

    used, folders = set(), set()
    for source, line in page.media:
        if REMOTE.match(source) or HOLE.search(source):
            continue
        file = (path.parent / source.split("?")[0].split("#")[0]).resolve()
        used.add(file)
        if not file.is_file():
            note(f"그림 파일이 없다: {source}", line)
        elif file.parent != path.parent.resolve():
            folders.add(file.parent)
    for folder in sorted(folders):
        for file in sorted(folder.iterdir()):
            if file.is_file() and not file.name.startswith(".") and file not in used:
                note(f"문서가 쓰지 않는 파일: {os.path.relpath(file, path.parent.resolve())}", 1)
    return page, tally


def main(args):
    if "-h" in args or "--help" in args:
        print(__doc__)
        return 0
    if len(args) != 1:
        print(__doc__)
        return 2
    path = Path(args[0])
    if not path.is_file():
        print(f"문서를 찾지 못했다: {path}", file=sys.stderr)
        return 2
    page, tally = check(path)
    for line, message in sorted(set(page.found)):
        print(f"{path.name}:{line}: {message}")
    if page.found:
        print(f"어긋난 곳 {len(set(page.found))}")
        return 1
    summary = " · ".join(f"{verdict} {count}" for verdict, count in tally.items())
    if page.mode == "spec":
        summary += f" · 결정할 것 {tally['결정 필요']}개"
    print(f"OK 케이스 {len(page.cases)}개 · {summary}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
