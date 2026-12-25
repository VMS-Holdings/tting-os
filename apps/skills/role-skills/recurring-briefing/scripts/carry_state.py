#!/usr/bin/env python3
"""지난 회차 결과물에 심어 둔 값을 읽고, 이번 회차 결과물이 그것을 이어받았는지 본다.

    python3 scripts/carry_state.py prev.html --day 2026-11-09     읽기
    python3 scripts/carry_state.py prev.html --check now.html     검사

결과물이 HTML 이면 요소의 data- 속성에서 읽는다. 속성을 심을 수 없는 글은 같은 칸을 적은 이어받기 파일(.json)에서 읽는다.

  무엇        HTML 속성                                        이어받기 파일
  판정일      data-round="2026-11-08"                          "round": "2026-11-08"
  핵심 수치   data-kpi="이름" data-value="숫자"                "kpi": [{"key", "value", "text"}]
  이슈        data-issue-key="이름표" data-since data-count    "issues": [{"key", "since", "count", "title"}]
  후속 작업   data-fu="FU-12" data-state data-kind data-pri    "followups": [{"id", "state", "kind", "pri", "owner", "since",
              data-owner data-since data-ticket                               "ticket", "title", "why", "done"}]
  미룬 것     data-deferred                                    "deferred": ["..."]

HTML 에서 제목, 왜, 완료 조건은 이슈와 후속 작업 요소 안의 data-field="title", "why", "done" 요소의 글에서 읽는다.
날짜는 YYYY-MM-DD 다. 채우지 못한 수치와 건수는 빈 값("" 이나 null)으로 둔다.
후속 작업의 상태는 신규, 미착수, 진행, 닫기 후보(열림)와 완료, 종결(닫힘)이고 종류는 조사형, 변경형이다.

읽기. --day 는 이번 회차의 판정일이다. 주면 날수를 센다.
  핵심 수치   지난 값. 빈 값이면 이번 회차에 증감을 적지 않는다
  이슈        이번에도 나오면 붙일 추세(지속 · N일째, N = 이번 판정일 − 처음 본 날 + 1),
              증가(지난 건수의 1.5배 이상)와 감소(절반 이하)로 적는 건수
  후속 작업   열린 것의 칸, 완료 조건, 지난 회차의 왜, 등록한 날부터 센 날수(미착수 · N일째 의 N = 이번 판정일 − 등록일 + 1),
              닫힌 것의 번호, 다음 번호(열린 것과 닫힌 것을 통틀어 가장 큰 번호 + 1)

검사. 지난 회차와 이번 회차의 결과물을 견줘 핵심 수치의 차이, 이슈의 추세, 후속 작업의 상태 변화와 날수를 낸다.
  어긋난 것   지난 회차의 핵심 수치나 열린 후속 작업이 없다. 새 번호가 지난 회차의 가장 큰 번호를 넘지 않는다.
              닫힌 번호를 다시 썼거나 가장 큰 번호가 줄었다. 등록일, 종류, 이슈의 처음 본 날이 바뀌었다.
              이어받은 것이 신규다. 변경형을 닫기 후보나 종결로 옮겼다. 닫기 후보를 거치지 않고 종결했다.
              칸의 값이 틀렸다(날짜, 숫자, 상태, 종류, 이름표와 번호의 꼴, 두 번 나온 이름)
  살펴볼 것   지난 회차의 이슈나 닫힌 후속 작업이 없다. 해소를 두 번 실었다. 닫기 후보가 두 회차째다.
              닫았던 것을 다시 열었다. 지난 회차에 없던 핵심 수치가 있다

종료 코드: 읽기는 0 읽었다, 1 심어 둔 값이 없거나 읽다가 걸린 것이 있다. 검사는 0 어긋난 것 없음, 1 어긋난 것 있음.
입력이 잘못되면(파일, 날짜, 판정일이 같거나 뒤집힌 두 회차) 까닭을 적고 2 로 끝난다.
"""
import argparse
import json
import math
import re
import sys
from datetime import date
from html.parser import HTMLParser
from pathlib import Path

OPEN = ("신규", "미착수", "진행", "닫기 후보")
CLOSED = ("완료", "종결")
KINDS = ("조사형", "변경형")
DAY = re.compile(r"\d{4}-\d{2}-\d{2}\Z")
KEY = re.compile(r"[a-z0-9]+(-[a-z0-9]+)+\Z")
FU_ID = re.compile(r"([A-Za-z]+)-(\d+)\Z")
UP, DOWN = 1.5, 0.5     # 지난 건수의 이 배수 이상이면 증가, 이하면 감소
MARKS = {"data-kpi": "kpi", "data-issue-key": "issue", "data-fu": "fu", "data-deferred": "deferred"}
FIELDS = ("title", "why", "done")      # 이슈와 후속 작업 안에서 따로 읽는 글
VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"}
BLOCK = {"article", "aside", "blockquote", "br", "dd", "details", "div", "dl", "dt", "footer", "h1", "h2", "h3", "h4", "h5",
         "h6", "header", "hr", "li", "main", "nav", "ol", "p", "pre", "section", "summary", "table", "td", "th", "tr", "ul"}
# 닫는 태그를 생략해도 되는 태그: 이 태그가 열리면 (닫을 태그, 그 너머로는 찾지 않는 태그)
IMPLIED = {"li": ({"li"}, {"ul", "ol"}), "dt": ({"dt", "dd"}, {"dl"}), "dd": ({"dt", "dd"}, {"dl"}),
           "tr": ({"tr"}, {"table"}), "td": ({"td", "th"}, {"tr", "table"}), "th": ({"td", "th"}, {"tr", "table"})}


def fail(message):
    print(f"carry_state: {message}", file=sys.stderr)
    sys.exit(2)


def squeeze(text):
    return " ".join(str(text).split())


def as_date(text):
    text = squeeze(text)
    try:
        return date.fromisoformat(text) if DAY.match(text) else None
    except ValueError:
        return None


def as_number(text):
    """빈 값은 None, 숫자가 아니면 False 를 돌려준다."""
    text = squeeze(text).replace(",", "")
    if not text:
        return None
    try:
        value = float(text)
    except ValueError:
        return False
    return value if math.isfinite(value) else False


def fmt(value, signed=False):
    if value is None:
        return "빈 값"
    value = round(value, 4) + 0.0       # -0.0 이 찍히지 않게 0.0 을 더한다
    return (f"{value:+,.4f}" if signed else f"{value:,.4f}").rstrip("0").rstrip(".")


class Reader(HTMLParser):
    """표시 속성이 붙은 요소마다 속성과 그 안의 글을 모은다."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.round, self.rows = None, []
        self.stack, self.live, self.mute = [], [], 0    # 열린 태그, 글을 모으는 중인 (깊이, 행, 칸), script 와 style 안

    def space(self, tag):
        if tag in BLOCK:
            self.handle_data(" ")

    def close_implied(self, tag):
        """닫는 태그를 생략한 목록 항목, 표의 줄과 칸, 문단을 다음 것이 열릴 때 닫는다."""
        closes, stops = IMPLIED.get(tag, ((), ()))
        cut = None
        for at in range(len(self.stack) - 1, -1, -1):
            if self.stack[at] in closes:
                cut = at
            if self.stack[at] in closes or self.stack[at] in stops:
                break
        if cut is None and tag in BLOCK and tag != "br":
            for at in range(len(self.stack) - 1, -1, -1):
                if self.stack[at] == "p":
                    cut = at
                if self.stack[at] in BLOCK:
                    break
        if cut is not None:
            del self.stack[cut:]
            self.live = [item for item in self.live if item[0] <= len(self.stack)]

    def handle_starttag(self, tag, attrs):
        attrs = {name: value or "" for name, value in attrs}
        self.close_implied(tag)
        self.space(tag)
        if tag in ("script", "style"):
            self.mute += 1
        if self.round is None and "data-round" in attrs:
            self.round = attrs["data-round"]
        depth = 0
        if tag not in VOID:
            self.stack.append(tag)
            depth = len(self.stack)
        kind = next((MARKS[name] for name in MARKS if name in attrs), None)
        if kind:
            # 닫는 태그를 빼먹은 앞 행이 이 행의 글까지 가져가지 않게, 같은 종류의 열린 행을 닫는다
            self.live = [item for item in self.live if item[1]["kind"] != kind]
            row = {"kind": kind, "attrs": attrs, "text": [], **{field: [] for field in FIELDS}}
            self.rows.append(row)
            if depth:
                self.live.append((depth, row, "text"))
        field = attrs.get("data-field")
        if depth and field in FIELDS:
            owner = next((row for _, row, slot in reversed(self.live)
                          if slot == "text" and row["kind"] in ("issue", "fu")), None)
            if owner is not None:
                self.live = [item for item in self.live if item[1] is not owner or item[2] == "text"]
                self.live.append((depth, owner, field))

    def handle_endtag(self, tag):
        if tag in ("script", "style") and self.mute:
            self.mute -= 1
        if tag in self.stack:
            while self.stack.pop() != tag:
                pass
            self.live = [item for item in self.live if item[0] <= len(self.stack)]
        self.space(tag)

    def handle_data(self, data):
        if not self.mute:
            for _, row, slot in self.live:
                row[slot].append(data)


def json_rows(data, path):
    """이어받기 파일을 HTML 에서 읽은 것과 같은 모양의 행으로 바꾼다."""
    names = {"kpi": ("kpi", {"key": "data-kpi", "value": "data-value"}),
             "issues": ("issue", {"key": "data-issue-key", "since": "data-since", "count": "data-count"}),
             "followups": ("fu", {"id": "data-fu", "state": "data-state", "kind": "data-kind", "pri": "data-pri",
                                  "owner": "data-owner", "since": "data-since", "ticket": "data-ticket"})}
    rows = []
    for name, (kind, mapping) in names.items():
        items = data.get(name) or []
        if not isinstance(items, list) or not all(isinstance(item, dict) for item in items):
            fail(f"{path}: {name} 는 {{ }} 의 목록이어야 한다")
        for item in items:
            text = lambda key: "" if item.get(key) is None else str(item.get(key))
            rows.append({"kind": kind, "attrs": {attr: text(key) for key, attr in mapping.items()},
                         "text": [text("text")], **{field: [text(field)] for field in FIELDS}})
    deferred = data.get("deferred") or []
    if not isinstance(deferred, list):
        fail(f"{path}: deferred 는 목록이어야 한다")
    rows += [{"kind": "deferred", "attrs": {}, "text": [str(item)]} for item in deferred]
    return rows


def load(path):
    try:
        text = Path(path).read_text(encoding="utf-8-sig")
    except (OSError, UnicodeDecodeError) as error:
        fail(f"{path}: 읽지 못했다: {error}")
    if Path(path).suffix.lower() == ".json" or text.lstrip().startswith("{"):
        try:
            data = json.loads(text)
        except ValueError as error:
            fail(f"{path}: JSON 으로 읽지 못했다: {error}")
        if not isinstance(data, dict):
            fail(f"{path}: 이어받기 파일은 {{ }} 하나여야 한다")
        round_text = "" if data.get("round") is None else str(data.get("round"))
        return build(round_text, json_rows(data, path))
    reader = Reader()
    reader.feed(text)
    reader.close()
    return build(reader.round or "", reader.rows)


def build(round_text, rows):
    """행을 이름으로 찾는 사전으로 바꾸고, 칸의 값이 틀린 곳을 problems 에 모은다."""
    state = {"round": as_date(round_text), "kpi": {}, "issues": {}, "fus": {}, "deferred": [], "problems": []}
    bad = state["problems"].append
    if state["round"] is None:
        bad(f"판정일(data-round, round)이 없거나 YYYY-MM-DD 가 아니다: {squeeze(round_text)!r}")

    def day_of(attrs, who, label):
        since = as_date(attrs.get("data-since", ""))
        if since is None:
            bad(f"{who}: {label}이 없거나 YYYY-MM-DD 가 아니다: {attrs.get('data-since', '')!r}")
        elif state["round"] and since > state["round"]:
            bad(f"{who}: {label} {since} 이 판정일 {state['round']} 보다 뒤다")
        return since

    for row in rows:
        attrs = {name: squeeze(value) for name, value in row["attrs"].items()}
        text, title, why, done = (squeeze("".join(row.get(slot, ()))) for slot in ("text",) + FIELDS)
        if row["kind"] == "deferred":
            if text:
                state["deferred"].append(text)
        elif row["kind"] == "kpi":
            key, value = attrs.get("data-kpi", ""), as_number(attrs.get("data-value", ""))
            if not key:
                bad("이름이 빈 핵심 수치가 있다")
            elif key in state["kpi"]:
                bad(f"핵심 수치 {key}: 두 번 나온다")
            else:
                if value is False:
                    bad(f"핵심 수치 {key}: 값이 숫자가 아니다: {attrs.get('data-value', '')!r}")
                state["kpi"][key] = {"value": None if value is False else value, "text": text}
        elif row["kind"] == "issue":
            key, count = attrs.get("data-issue-key", ""), as_number(attrs.get("data-count", ""))
            if not key:
                bad("이름표가 빈 이슈가 있다")
            elif key in state["issues"]:
                bad(f"이슈 {key}: 이름표가 두 번 나온다")
            else:
                if not KEY.match(key):
                    bad(f"이슈 {key}: 이름표는 영어 소문자, 숫자, - 로 쓰고 - 로 두 마디 이상을 잇는다")
                if count is False or (count is not None and count < 0):
                    bad(f"이슈 {key}: 건수가 0 이상의 숫자가 아니다: {attrs.get('data-count', '')!r}")
                    count = None
                state["issues"][key] = {"since": day_of(attrs, f"이슈 {key}", "처음 본 날"), "count": count,
                                        "title": title or text}
        else:
            name, match = attrs.get("data-fu", ""), FU_ID.match(attrs.get("data-fu", ""))
            if not match:
                bad(f"후속 작업의 번호가 글자-숫자 꼴이 아니다: {name!r}")
                continue
            key = (match.group(1).upper(), int(match.group(2)))
            if key in state["fus"]:
                bad(f"{name}: 번호가 두 번 나온다")
                continue
            status, kind = attrs.get("data-state", ""), attrs.get("data-kind", "")
            if status not in OPEN + CLOSED:
                bad(f"{name}: 상태가 {', '.join(OPEN + CLOSED)} 가운데 하나가 아니다: {status!r}")
            if kind not in KINDS:
                bad(f"{name}: 종류가 {', '.join(KINDS)} 가운데 하나가 아니다: {kind!r}")
            state["fus"][key] = {"id": name, "prefix": match.group(1), "width": len(match.group(2)), "state": status,
                                 "kind": kind, "pri": attrs.get("data-pri", ""), "owner": attrs.get("data-owner", ""),
                                 "ticket": attrs.get("data-ticket", ""), "since": day_of(attrs, name, "등록일"),
                                 "title": title or text, "why": why, "done": done}
    if len({key[0] for key in state["fus"]}) > 1:
        bad("후속 작업 번호의 머리글자가 섞였다: " + ", ".join(sorted({fu["prefix"] for fu in state["fus"].values()})))
    return state


def empty(state):
    return not (state["kpi"] or state["issues"] or state["fus"] or state["deferred"])


def top(state):
    """가장 큰 번호의 후속 작업. 없으면 None."""
    return state["fus"][max(state["fus"], key=lambda key: key[1])] if state["fus"] else None


def nth(day, since):
    return (day - since).days + 1 if day and since else None


def days_open(fu, day):
    """열린 후속 작업이 등록한 날부터 며칠째인지. 닫혔거나 날짜가 없으면 - 다."""
    days = nth(day, fu["since"])
    return f"{days}일째" if days and fu["state"] in OPEN else "-"


def trend(before, now, since, day):
    """지난 건수와 이번 건수로 추세를 낸다. None 은 그 회차에 건수를 채우지 못한 것이다."""
    if now is None:
        return "정하지 못함 (이번 건수가 비었다)"
    if before == 0:
        return "재등장" if now > 0 else "싣지 않음 (지난 회차에 해소로 실었다)"
    if now == 0:
        return "해소"
    days = nth(day, since)
    label = f"지속 · {days}일째" if days else "지속"
    if before and now >= UP * before:
        label += " · 증가"
    elif before and now <= DOWN * before:
        label += " · 감소"
    return label


def cell(text):
    return (text or "-").replace("|", "/")


def table(head, rows):
    print("| " + " | ".join(head) + " |")
    print("|" + "---|" * len(head))
    for row in rows:
        print("| " + " | ".join(cell(str(value)) for value in row) + " |")


def order_check(before, after, what):
    if before and after and after == before:
        fail(f"{what} {after} 이 지난 회차의 판정일과 같다. 같은 회차를 다시 돌리는 것이면 그 앞 회차의 결과물을 지난 회차로 준다")
    if before and after and after < before:
        fail(f"{what} {after} 이 지난 회차의 판정일 {before} 보다 앞이다. 두 결과물의 순서를 본다")


def show_read(prev, day):
    order_check(prev["round"], day, "--day")
    if empty(prev):
        print("심어 둔 값이 없다. 틀을 바꾸기 전의 결과물이면 그 값을 이어받기 파일로 한 번 옮겨 적어 지난 회차로 쓴다.")
        return 1
    opened = [fu for fu in prev["fus"].values() if fu["state"] not in CLOSED]
    closed = [fu for fu in prev["fus"].values() if fu["state"] in CLOSED]
    print(f"지난 판정일 {prev['round'] or '없음'} · 핵심 수치 {len(prev['kpi'])} · 이슈 {len(prev['issues'])} · "
          f"후속 작업 {len(prev['fus'])} (열림 {len(opened)}, 닫힘 {len(closed)}) · 미룬 것 {len(prev['deferred'])}")
    print(f"이번 판정일 {day} 로 날수를 셌다." if day else "--day 를 주지 않아 날수는 세지 않았다.")
    notes = []
    if prev["kpi"]:
        print("\n## 핵심 수치\n")
        table(("이름", "지난 값", "적힌 글"), [(key, fmt(kpi["value"]), kpi["text"]) for key, kpi in prev["kpi"].items()])
        notes += [f"핵심 수치 {key}: 지난 값이 비어 있다. 이번 회차에 증감을 적지 않는다."
                  for key, kpi in prev["kpi"].items() if kpi["value"] is None]
    if prev["issues"]:
        print("\n## 이슈\n")
        rows = []
        for key, issue in prev["issues"].items():
            count, days = issue["count"], nth(day, issue["since"])
            if count == 0:
                again, up, down = "재등장", "-", "-"
                notes.append(f"이슈 {key}: 지난 회차에 해소로 실었다. 이번에도 0건이면 싣지 않는다.")
            else:
                again = f"지속 · {days}일째" if days else "지속"
                up, down = (f"{fmt(UP * count)} 이상", f"{fmt(DOWN * count)} 이하") if count else ("-", "-")
                if count is None:
                    notes.append(f"이슈 {key}: 지난 건수가 비어 있다. 증가와 감소는 붙이지 않는다.")
            rows.append((key, issue["since"] or "-", fmt(count), again, up, down, issue["title"]))
        table(("이름표", "처음 본 날", "지난 건수", "이번에도 나오면", "증가로 적는 건수", "감소로 적는 건수", "제목"), rows)
    if prev["fus"]:
        print("\n## 후속 작업\n")
        if opened:
            rows = []
            for fu in opened:
                rows.append((fu["id"], fu["state"], fu["kind"], fu["pri"], fu["owner"], fu["since"] or "-",
                             days_open(fu, day), fu["ticket"], fu["title"]))
            table(("번호", "상태", "종류", "우선순위", "담당", "등록일", "날수", "티켓", "제목"), rows)
            print("\n완료 조건과 지난 회차의 왜")
            for fu in opened:
                print(f"- {fu['id']} 완료 조건: {fu['done'] or '적힌 것이 없다'}")
                print(f"  지난 회차의 왜: {fu['why'] or '적힌 것이 없다'}")
        if closed:
            print("\n닫힌 것: " + ", ".join(f"{fu['id']} {fu['state']}" for fu in closed))
        last = top(prev)
        width = max(fu["width"] for fu in prev["fus"].values())
        print(f"\n다음 번호: {last['prefix']}-{str(max(key[1] for key in prev['fus']) + 1).zfill(width)}")
    if prev["deferred"]:
        print("\n## 미룬 것\n")
        print("\n".join(f"- {text}" for text in prev["deferred"]))
    if notes:
        print("\n## 덧붙일 줄\n")
        print("\n".join(f"- {note}" for note in notes))
    if prev["problems"]:
        print("\n## 읽다가 걸린 것\n")
        print("\n".join(f"- {problem}" for problem in prev["problems"]))
    return 1 if prev["problems"] else 0


def show_check(prev, now):
    order_check(prev["round"], now["round"], "이번 회차의 판정일")
    if empty(prev):
        fail("지난 회차의 결과물에 심어 둔 값이 없다. 견줄 것이 없다")
    day = now["round"]
    wrong, look = list(now["problems"]), []
    print(f"지난 판정일 {prev['round'] or '없음'} → 이번 판정일 {day or '없음'}")

    if prev["kpi"] or now["kpi"]:
        print("\n## 핵심 수치\n")
        rows = []
        for key in list(prev["kpi"]) + [key for key in now["kpi"] if key not in prev["kpi"]]:
            before, after = prev["kpi"].get(key), now["kpi"].get(key)
            if after is None:
                wrong.append(f"핵심 수치 {key}: 지난 회차에 있었는데 이번 결과물에 없다. 이름을 바꾸거나 지우면 증감이 끊긴다")
                rows.append((key, f"{fmt(before['value'])} → 빠짐", "-"))
                continue
            if before is None:
                look.append(f"핵심 수치 {key}: 지난 회차에 없던 이름이다. 이번 회차에는 증감이 없다")
            old = before["value"] if before else None
            known = old is not None and after["value"] is not None
            rows.append((key, f"{fmt(old) if before else '없음'} → {fmt(after['value'])}",
                         fmt(after["value"] - old, True) if known else "-"))
        table(("이름", "지난 값 → 이번 값", "차이"), rows)

    if prev["issues"] or now["issues"]:
        print("\n## 이슈\n")
        rows = []
        for key, before in prev["issues"].items():
            after = now["issues"].get(key)
            if after is None:
                if before["count"] != 0:
                    look.append(f"이슈 {key}: 지난 회차에 있었는데 이번 결과물에 없다. 이번에 0건이면 건수 0 으로 한 번 싣고, "
                                "다른 이름표에 합쳤으면 합친 쪽에 근거를 적는다")
                rows.append((key, f"{fmt(before['count'])} → 빠짐", "-"))
                continue
            label = trend(before["count"], after["count"], before["since"], day)
            rows.append((key, f"{fmt(before['count'])} → {fmt(after['count'])}", label))
            if label.startswith("싣지 않음"):
                look.append(f"이슈 {key}: 지난 회차에 해소로 실었는데 이번에도 0건으로 실려 있다. 해소는 한 번만 싣는다")
            if before["since"] and after["since"] and after["since"] != before["since"]:
                wrong.append(f"이슈 {key}: 처음 본 날이 {before['since']} 에서 {after['since']} 로 바뀌었다. "
                             "처음 본 날은 한 번 적으면 바꾸지 않는다")
        rows += [(key, f"없음 → {fmt(after['count'])}", "지난 회차에 없음. 이름표 사전에 있으면 재등장, 없으면 신규")
                 for key, after in now["issues"].items() if key not in prev["issues"]]
        table(("이름표", "지난 건수 → 이번 건수", "추세"), rows)

    if prev["fus"] or now["fus"]:
        print("\n## 후속 작업\n")
        rows, last = [], top(prev)
        for key, before in prev["fus"].items():
            after = now["fus"].get(key)
            if after is None:
                rows.append((before["id"], f"{before['state']} → 빠짐", before["kind"], "-"))
                if before["state"] in CLOSED:
                    look.append(f"{before['id']}: 닫힌 후속 작업이 이번 결과물에 없다. 닫힌 것도 번호와 함께 남긴다")
                else:
                    wrong.append(f"{before['id']}: 지난 회차에 열려 있었는데({before['state']}) 이번 결과물에 없다. "
                                 "열린 후속 작업은 모두 옮긴다")
                continue
            name, old, new = after["id"], before["state"], after["state"]
            rows.append((name, f"{old} → {new}", after["kind"], days_open(after, day)))
            if before["since"] and after["since"] and before["since"] != after["since"]:
                wrong.append(f"{name}: 등록일이 {before['since']} 에서 {after['since']} 로 바뀌었다")
            if before["kind"] in KINDS and after["kind"] in KINDS and before["kind"] != after["kind"]:
                wrong.append(f"{name}: 종류가 {before['kind']} 에서 {after['kind']} 으로 바뀌었다")
            if new == "신규" and old in CLOSED:
                wrong.append(f"{name}: 닫힌 번호를 새 작업에 다시 썼다. 닫힌 번호도 다시 쓰지 않는다")
            elif new == "신규":
                wrong.append(f"{name}: 지난 회차에도 있던 것이다. 신규는 처음 등록한 회차에만 쓴다")
            elif old in CLOSED and new in OPEN:
                look.append(f"{name}: 닫았던 것을 다시 열었다({old} → {new}). 완료 조건이 다시 깨진 것이면 미착수로 열고 재개라고 적는다")
            if old == new == "닫기 후보":
                look.append(f"{name}: 닫기 후보가 두 회차째다. 이번에도 0건이면 종결하고, 신호가 다시 나왔으면 미착수나 진행으로 옮긴다. "
                            "신호를 조회하지 못했으면 그대로 둔다")
        for key, after in now["fus"].items():
            before = prev["fus"].get(key)
            name, old, new = after["id"], before["state"] if before else None, after["state"]
            if before is None:
                rows.append((name, f"없음 → {new}", after["kind"], days_open(after, day)))
                if last and key[1] <= max(number for _, number in prev["fus"]):
                    wrong.append(f"{name}: 새 후속 작업의 번호가 지난 회차의 가장 큰 번호 {last['id']} 를 넘지 않는다. "
                                 "새 번호는 가장 큰 번호 + 1 부터 쓴다")
            if new == old:
                continue
            if after["kind"] == "변경형" and new in ("닫기 후보", "종결"):
                wrong.append(f"{name}: 변경형을 {new} 로 옮겼다. 변경형은 신호가 0건이라고 닫지 않는다. "
                             "그 변경이 들어간 것이 보일 때만 완료로 닫는다")
            elif new == "종결" and old != "닫기 후보":
                wrong.append(f"{name}: 닫기 후보를 거치지 않고 종결했다({old or '없음'} → 종결). 조사형은 두 회차 연속 0건일 때 종결한다")
        table(("번호", "지난 상태 → 이번 상태", "종류", "날수"), rows)
        if last and (not now["fus"] or max(key[1] for key in now["fus"]) < max(key[1] for key in prev["fus"])):
            wrong.append(f"가장 큰 번호가 {last['id']} 에서 줄었다. 다음 회차가 이미 쓴 번호를 다시 내게 된다")

    for title, lines in (("지난 회차를 읽다가 걸린 것", prev["problems"]), ("어긋난 것", wrong), ("살펴볼 것", look)):
        if lines:
            print(f"\n## {title}\n")
            print("\n".join(f"- {line}" for line in lines))
    print(f"\n결과: 어긋난 것 {len(wrong)}건, 살펴볼 것 {len(look)}건")
    return 1 if wrong else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("prev", help="지난 회차의 결과물(.html)이나 이어받기 파일(.json)")
    parser.add_argument("--day", help="읽기: 이번 회차의 판정일 (YYYY-MM-DD)")
    parser.add_argument("--check", metavar="NOW", help="검사: 이번 회차의 결과물이나 이어받기 파일")
    args = parser.parse_args()
    if args.day and args.check:
        fail("--day 와 --check 는 함께 쓰지 않는다. 검사는 이번 결과물에 심은 판정일을 쓴다")
    day = None
    if args.day:
        day = as_date(args.day)
        if day is None:
            fail(f"--day 는 YYYY-MM-DD 로 쓴다: {args.day!r}")
    prev = load(args.prev)
    sys.exit(show_check(prev, load(args.check)) if args.check else show_read(prev, day))


if __name__ == "__main__":
    main()
