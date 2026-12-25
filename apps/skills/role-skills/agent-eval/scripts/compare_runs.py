#!/usr/bin/env python3
"""고치기 전(v1)과 고친 뒤(v2)의 라벨을 사례별로 짝지어, 고칠 묶음과 회귀 묶음의 전이를 따로 센다.

    python3 compare_runs.py <v1.csv> <v2.csv> --target-axis <문제 축> [--problem LOW] [--out cases.csv]

두 CSV 의 열: case_id, set(target 이나 regression), 축마다 라벨(HIGH, MEDIUM, LOW) 한 열.
`<축>__human` 열이 있고 값이 차 있으면 사람이 붙인 그 값을 쓴다.
두 묶음을 합친 수치는 내지 않는다.

  --target-axis  고칠 묶음의 문제를 정의하는 축
  --problem      v1 에서 문제가 재현된 것으로 볼 라벨. 쉼표로 여럿 (기본 LOW)
  --out          사례별 표를 쓸 CSV. 사람 검수 표의 재료다
"""
import argparse
import csv
import sys
from collections import Counter

RANK = {"LOW": 0, "MEDIUM": 1, "HIGH": 2}
SETS = {"target": "고칠 묶음", "regression": "회귀 묶음"}
TARGET_ORDER = ["해소", "부분해소", "미해소", "재현안됨", "판정불가"]
KEEP_ORDER = ["동등", "악화", "개선(플래그)", "판정불가"]
WORST = ["악화", "판정불가", "개선(플래그)", "동등"]
SMALL = 4  # 분모가 이보다 작으면 비율을 붙이지 않는다


def read(path):
    try:
        with open(path, newline="", encoding="utf-8-sig") as handle:
            rows = list(csv.DictReader(handle))
    except OSError as error:
        sys.exit(f"파일을 읽지 못했다: {path} ({error.strerror})")
    if not rows or "case_id" not in rows[0] or "set" not in rows[0]:
        sys.exit(f"{path}: case_id 와 set 열이 있어야 한다")
    by_id = {}
    for row in rows:
        case, group = (row["case_id"] or "").strip(), (row["set"] or "").strip()
        if not case or group not in SETS:
            sys.exit(f"{path}: case_id 가 비었거나 set 이 target, regression 이 아닌 행이 있다 ({case or '빈 값'}, {group or '빈 값'})")
        if case in by_id:
            sys.exit(f"{path}: case_id 가 겹친다 ({case}). 한 사례는 한 행, 한 묶음에만 둔다")
        by_id[case] = row
    return by_id


def label(row, axis):
    human = (row.get(axis + "__human") or "").strip().upper()
    return human or (row.get(axis) or "").strip().upper()


def target_move(before, after, problem):
    if before not in RANK or after not in RANK:
        return "판정불가"
    if before not in problem:
        return "재현안됨"
    if after == "HIGH":
        return "해소"
    return "부분해소" if RANK[after] > RANK[before] else "미해소"


def keep_move(before, after):
    if before not in RANK or after not in RANK:
        return "판정불가"
    if RANK[after] < RANK[before]:
        return "악화"
    return "개선(플래그)" if RANK[after] > RANK[before] else "동등"


def share(part, whole):
    return f"{part}/{whole}" + (f" ({round(100 * part / whole)}%)" if whole >= SMALL else "")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("baseline")
    parser.add_argument("candidate")
    parser.add_argument("--target-axis", required=True)
    parser.add_argument("--problem", default="LOW")
    parser.add_argument("--out")
    args = parser.parse_args()
    problem = {p.strip().upper() for p in args.problem.split(",") if p.strip()}
    if not problem or not problem <= set(RANK) or "HIGH" in problem:
        sys.exit("--problem 에는 LOW 나 MEDIUM 을 쓴다")

    v1, v2 = read(args.baseline), read(args.candidate)
    columns = [c for c in next(iter(v1.values())) if c not in ("case_id", "set") and not c.endswith("__human")]
    axes = [c for c in columns if any(label(row, c) in RANK for row in list(v1.values()) + list(v2.values()))]
    if args.target_axis not in axes:
        sys.exit(f"--target-axis {args.target_axis} 가 라벨 열에 없다. 라벨 열: {', '.join(axes) or '없음'}")
    moved = [case for case in v1 if case in v2 and v1[case]["set"].strip() != v2[case]["set"].strip()]
    if moved:
        sys.exit(f"두 파일에서 묶음이 다른 사례가 있다: {', '.join(moved[:5])}. 묶음은 실행 전에 정하고 바꾸지 않는다")

    cases, per_axis = [], Counter()
    for case, old in v1.items():
        if case not in v2:
            continue
        group, moves = old["set"].strip(), {}
        for axis in axes:
            before, after = label(old, axis), label(v2[case], axis)
            is_problem_axis = group == "target" and axis == args.target_axis
            moves[axis] = target_move(before, after, problem) if is_problem_axis else keep_move(before, after)
            per_axis[(group, axis, moves[axis])] += 1
        if group == "target":
            overall = moves[args.target_axis]
            side = [axis for axis in axes if axis != args.target_axis and moves[axis] == "악화"]
        else:
            overall = min(moves.values(), key=WORST.index)
            side = []
        cases.append({"case_id": case, "set": group, "moves": moves, "overall": overall, "side": side,
                      "labels": {axis: (label(old, axis), label(v2[case], axis)) for axis in axes}})

    only_v1, only_v2 = sorted(set(v1) - set(v2)), sorted(set(v2) - set(v1))
    print(f"# v1 → v2 비교: 짝지은 사례 {len(cases)}건, v2 에 없는 사례 {len(only_v1)}건, v1 에 없는 사례 {len(only_v2)}건")
    if only_v1 or only_v2:
        print(f"짝이 없는 사례는 세지 않았다: {', '.join((only_v1 + only_v2)[:10])}")

    target = [c for c in cases if c["set"] == "target"]
    count = Counter(c["overall"] for c in target)
    shown = len(target) - count["재현안됨"] - count["판정불가"]
    print(f"\n## 고칠 묶음 {len(target)}건 (문제 축 {args.target_axis}, v1 이 {', '.join(sorted(problem))} 이면 재현)")
    if target:
        print(f"재현 {share(shown, len(target))}, 해소 {share(count['해소'], shown) if shown else 0}, 부분해소 {count['부분해소']}, "
              f"미해소 {count['미해소']}, 재현안됨 {count['재현안됨']}, 판정불가 {count['판정불가']}")
        side = [c for c in target if c["side"]]
        print(f"다른 축이 나빠진 사례(부작용) {len(side)}건" + "".join(f"\n- {c['case_id']}: {', '.join(c['side'])}" for c in side))

    keep = [c for c in cases if c["set"] == "regression"]
    count = Counter(c["overall"] for c in keep)
    print(f"\n## 회귀 묶음 {len(keep)}건")
    if keep:
        print(f"동등 {share(count['동등'], len(keep))}, 악화 {count['악화']}, 개선(플래그) {count['개선(플래그)']}, 판정불가 {count['판정불가']}")
        for kind in ("악화", "개선(플래그)", "판정불가"):
            for c in keep:
                if c["overall"] == kind:
                    which = [axis for axis in axes if c["moves"][axis] == kind]
                    print(f"- {kind} {c['case_id']}: " + ", ".join(f"{a} {c['labels'][a][0] or '빈 값'}→{c['labels'][a][1] or '빈 값'}" for a in which))

    print("\n## 축별 전이\n\n| 묶음 | 축 | " + " | ".join(TARGET_ORDER[:4] + KEEP_ORDER) + " |\n|---|---|" + "---|" * 8)
    for group in ("target", "regression"):
        for axis in axes:
            is_problem_axis = group == "target" and axis == args.target_axis
            cells = [str(per_axis[(group, axis, kind)]) if is_problem_axis else "" for kind in TARGET_ORDER[:4]]
            cells += [str(per_axis[(group, axis, kind)]) if not is_problem_axis or kind == "판정불가" else "" for kind in KEEP_ORDER]
            if any(per_axis[(group, axis, kind)] for kind in set(TARGET_ORDER + KEEP_ORDER)):
                print(f"| {SETS[group]} | {axis} | " + " | ".join(cells) + " |")

    if args.out:
        with open(args.out, "w", newline="", encoding="utf-8-sig") as handle:
            writer = csv.writer(handle)
            head = ["case_id", "set"]
            for axis in axes:
                head += [f"{axis}@v1", f"{axis}@v2", f"{axis}@전이"]
            writer.writerow(head + ["전이", "부작용 축", "사람 판정", "사유"])
            for c in cases:
                row = [c["case_id"], c["set"]]
                for axis in axes:
                    row += [c["labels"][axis][0], c["labels"][axis][1], c["moves"][axis]]
                writer.writerow(row + [c["overall"], ";".join(c["side"]), "", ""])
        print(f"\n사례별 표: {args.out} ({len(cases)}행)")


if __name__ == "__main__":
    main()
