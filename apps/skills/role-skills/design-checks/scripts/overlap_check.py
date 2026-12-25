#!/usr/bin/env python3
"""상자와 선의 좌표만으로 겹침, 좁은 간격, 화면 밖, 상자를 지나는 선을 찾는다. 설치할 것이 없다.

    python3 overlap_check.py layout.json [--gap 40]

layout.json 은 상자 목록이거나 {"canvas": {"w": 1200, "h": 700}, "boxes": [...], "lines": [...]} 이다.

  상자  {"id": "a", "x": 0, "y": 0, "w": 200, "h": 80}
        x, y 는 왼쪽 위다. 가운데로 줄 때는 cx, cy 를 쓴다.
        글자는 w, h 대신 "text" 와 "font"(글자 크기)를 주면 크기를 어림한다.
        "in": "a"      이 상자가 a 안에 들어 있어야 한다
        "bleed": true  화면 밖으로 나가도 된다
  선    {"id": "a-b", "points": [[200, 40], [400, 40]], "ends": ["a", "b"]}
        ends 는 선이 붙은 상자다. 그 상자를 지나는 것은 세지 않는다.

찾은 것이 있으면 1 로 끝난다.
"""
import argparse
import json
import sys
import unicodedata
from itertools import combinations

KINDS = ("겹침", "포함", "삐져나옴", "간격 부족", "화면 밖", "선이 상자를 지남", "선 교차")
EPS = 1e-9


def num(value):
    return f"{value:.1f}".rstrip("0").rstrip(".")


def text_size(text, font):
    """글자 상자의 크기를 어림한다. 전각 글자(한글, 한자)는 font, 그 밖은 font x 0.6, 줄 높이는 font x 1.2."""
    lines = str(text).split("\n")
    width = max(sum(font if unicodedata.east_asian_width(ch) in "WF" else font * 0.6 for ch in line) for line in lines)
    return width, font * 1.2 * len(lines)


class Box:
    def __init__(self, item, index):
        self.name = str(item.get("id", f"#{index + 1}"))
        w, h = item.get("w"), item.get("h")
        self.guessed = w is None or h is None
        if self.guessed:
            if "text" not in item or "font" not in item:
                raise ValueError(f"{self.name}: w, h 가 없으면 text 와 font 가 있어야 한다")
            guess = text_size(item["text"], item["font"])
            w, h = (guess[0] if w is None else w), (guess[1] if h is None else h)
        try:
            self.x = item["cx"] - w / 2 if "cx" in item else item["x"]
            self.y = item["cy"] - h / 2 if "cy" in item else item["y"]
        except KeyError as missing:
            raise ValueError(f"{self.name}: {missing.args[0]} 가 없다") from None
        self.right, self.bottom = self.x + w, self.y + h
        self.parent = None if item.get("in") is None else str(item["in"])
        self.bleed = bool(item.get("bleed"))
        self.label = self.name + ("(어림)" if self.guessed else "")

    def outside(self, x, y, right, bottom):
        """(x, y, right, bottom) 밖으로 나간 쪽과 길이를 글로 낸다."""
        sides = (("왼쪽", x - self.x), ("위쪽", y - self.y), ("오른쪽", self.right - right), ("아래쪽", self.bottom - bottom))
        return ", ".join(f"{side}으로 {num(over)}px" for side, over in sides if over > EPS)


def crosses(p, q, box):
    """선분 p-q 가 상자 안쪽을 지나면 True. 변에 닿기만 하는 것은 세지 않는다."""
    t0, t1 = 0.0, 1.0
    for start, delta, low, high in ((p[0], q[0] - p[0], box.x, box.right), (p[1], q[1] - p[1], box.y, box.bottom)):
        if delta == 0:
            if not low < start < high:
                return False
        else:
            a, b = sorted(((low - start) / delta, (high - start) / delta))
            t0, t1 = max(t0, a), min(t1, b)
    return t1 - t0 > EPS


def meet(p1, p2, p3, p4):
    """두 선분이 끝점이 아닌 곳에서 엇갈리면 만나는 점을, 아니면 None 을 낸다."""
    d = (p2[0] - p1[0]) * (p4[1] - p3[1]) - (p2[1] - p1[1]) * (p4[0] - p3[0])
    if d == 0:
        return None
    t = ((p3[0] - p1[0]) * (p4[1] - p3[1]) - (p3[1] - p1[1]) * (p4[0] - p3[0])) / d
    u = ((p3[0] - p1[0]) * (p2[1] - p1[1]) - (p3[1] - p1[1]) * (p2[0] - p1[0])) / d
    if EPS < t < 1 - EPS and EPS < u < 1 - EPS:
        return p1[0] + t * (p2[0] - p1[0]), p1[1] + t * (p2[1] - p1[1])
    return None


def check(layout, gap):
    if isinstance(layout, list):
        layout = {"boxes": layout}
    if not isinstance(layout, dict):
        raise ValueError("상자 목록이나 {canvas, boxes, lines} 가 아니다")
    boxes = [Box(item, index) for index, item in enumerate(layout.get("boxes", []))]
    by_name = {box.name: box for box in boxes}
    if len(by_name) != len(boxes):
        raise ValueError("id 가 같은 상자가 있다")
    for box in boxes:
        if box.parent is not None and box.parent not in by_name:
            raise ValueError(f"{box.name}: in 이 가리키는 상자 {box.parent} 가 없다")

    def family(box):
        """자기와 조상의 이름."""
        names = set()
        while box is not None and box.name not in names:
            names.add(box.name)
            box = by_name.get(box.parent)
        return names

    found = []
    for a, b in combinations(boxes, 2):
        if a.parent == b.name or b.parent == a.name:
            child, parent = (a, b) if a.parent == b.name else (b, a)
            over = child.outside(parent.x, parent.y, parent.right, parent.bottom)
            if over:
                found.append(("삐져나옴", f"{parent.label} 안의 {child.label}: {over} 나갔다"))
            continue
        if a.name in family(b) or b.name in family(a):
            continue
        dx = max(a.x, b.x) - min(a.right, b.right)  # 떨어진 거리. 음수면 그만큼 겹친다
        dy = max(a.y, b.y) - min(a.bottom, b.bottom)
        if dx < -EPS and dy < -EPS:
            inner = next((s for s, o in ((a, b), (b, a)) if not s.outside(o.x, o.y, o.right, o.bottom)), None)
            if inner is not None:
                outer = b if inner is a else a
                found.append(("포함", f"{outer.label} 안의 {inner.label}: in 선언이 없다"))
            else:
                found.append(("겹침", f"{a.label} x {b.label}: 가로 {num(-dx)}px, 세로 {num(-dy)}px 겹친다"))
        elif a.parent is None and b.parent is None and max(dx, dy) < gap - EPS:
            apart = f"가로 {num(dx)}px" if dx >= dy else f"세로 {num(dy)}px"
            found.append(("간격 부족", f"{a.label} x {b.label}: {apart} 떨어져 있다 (기준 {num(gap)}px)"))

    lines = []
    for index, item in enumerate(layout.get("lines", [])):
        name = str(item.get("id", f"선#{index + 1}"))
        points = item.get("points", [])
        if len(points) < 2 or any(len(point) != 2 for point in points):
            raise ValueError(f"{name}: points 는 [x, y] 가 둘 이상이어야 한다")
        ends = {str(end) for end in item.get("ends", [])}
        if ends - set(by_name):
            raise ValueError(f"{name}: ends 가 가리키는 상자 {', '.join(sorted(ends - set(by_name)))} 가 없다")
        lines.append((name, points, ends))
    for name, points, ends in lines:
        attached = set().union(*(family(by_name[end]) for end in ends)) if ends else set()
        for box in boxes:
            if box.name in attached or family(box) & ends:
                continue
            if any(crosses(p, q, box) for p, q in zip(points, points[1:])):
                found.append(("선이 상자를 지남", f"{name}: 상자 {box.label} 안쪽을 지난다"))
    for (name_a, points_a, _), (name_b, points_b, _) in combinations(lines, 2):
        for p1, p2 in zip(points_a, points_a[1:]):
            for p3, p4 in zip(points_b, points_b[1:]):
                at = meet(p1, p2, p3, p4)
                if at:
                    found.append(("선 교차", f"{name_a} x {name_b}: ({num(at[0])}, {num(at[1])}) 에서 엇갈린다"))

    canvas = layout.get("canvas")
    if canvas:
        if "w" not in canvas or "h" not in canvas:
            raise ValueError("canvas 에는 w 와 h 가 있어야 한다")
        left, top = canvas.get("x", 0), canvas.get("y", 0)
        edge = (left, top, left + canvas["w"], top + canvas["h"])
        for box in boxes:
            over = "" if box.bleed else box.outside(*edge)
            if over:
                found.append(("화면 밖", f"{box.label}: {over} 나갔다"))
        for name, points, _ in lines:
            if any(not (edge[0] <= x <= edge[2] and edge[1] <= y <= edge[3]) for x, y in points):
                found.append(("화면 밖", f"{name}: 화면 밖에 점이 있다"))
    return boxes, lines, found


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("layout", help="상자와 선을 적은 JSON 파일. - 이면 표준 입력")
    parser.add_argument("--gap", type=float, default=40, help="in 이 없는 상자끼리 떨어져 있어야 하는 거리 (기본 40)")
    args = parser.parse_args()
    try:
        with (sys.stdin if args.layout == "-" else open(args.layout, encoding="utf-8")) as source:
            boxes, lines, found = check(json.load(source), args.gap)
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"입력을 읽지 못했다: {error}", file=sys.stderr)
        return 2
    print(f"상자 {len(boxes)}개, 선 {len(lines)}개, 간격 기준 {num(args.gap)}px")
    for box in boxes:
        if box.guessed:
            print(f"어림한 크기\t{box.name}: {num(box.right - box.x)} x {num(box.bottom - box.y)}")
    found.sort(key=lambda item: KINDS.index(item[0]))
    for kind, text in found:
        print(f"{kind}\t{text}")
    print("합계: " + ", ".join(f"{kind} {sum(k == kind for k, _ in found)}" for kind in KINDS))
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
