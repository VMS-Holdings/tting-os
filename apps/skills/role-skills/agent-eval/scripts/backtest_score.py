#!/usr/bin/env python3
"""백테스트 판정 결과를 정답과 견줘 판정률, 적중률, 라벨별 기준선과 배수를 층마다 따로 센다.

    python3 backtest_score.py <명단.csv> <answers.csv> <judged.jsonl>... [--rule rule.csv] [--labels A,B,C]

명단.csv 는 backtest_bundle.py 가 쓴 것이다(id, stratum, status, batch).
answers.csv 의 열: id, label, 세부 정답이 있으면 fine. 정답이 여럿인 사람은 여러 행으로 적는다.
judged.jsonl 은 한 줄에 한 사람의 JSON 이다. id, top1(라벨 코드나 NONE), confidence(high, medium, low), 있으면 top1_fine.

  판정률  라벨을 낸 사람 / 표본 전체. 기록이 없어 판정에 보내지 않은 사람도 분모에 든다
  적중률  top1 이 그 사람의 정답 가운데 하나인 사람 / 라벨을 낸 사람
  기준선  표본 가운데 그 라벨이 정답인 사람의 비율
  배수    그 라벨의 적중률 ÷ 기준선

정답이 없는 사람은 빼고 센다. 층을 합친 수치는 내지 않는다. 분모가 4 미만이면 건수만 적는다.
판정에 보냈는데 출력에 없는 사람, 명단에 없는 id, --labels 밖의 라벨이 있으면 수치를 잠정값으로 내고
마지막 줄에 「고칠 곳」을 적은 뒤 종료 코드 1 로 끝난다. 빠진 사람이 든 묶음을 다시 돌린 뒤 다시 센다.
입력이나 인자를 읽지 못하면 수치 없이 종료 코드 2 로 끝난다.

  --rule    기존 규칙이 붙인 라벨의 CSV(id, label). 주면 같은 사람들에게 규칙이 맞힌 비율을 함께 낸다
  --labels  쓸 수 있는 라벨 코드. 쉼표로 나눈다
"""
import argparse
import csv
import json
import sys
from collections import Counter, defaultdict

SMALL = 4  # 분모가 이보다 작으면 비율을 붙이지 않는다
CONFIDENCE = ["high", "medium", "low"]


def stop(message):
    """입력이나 인자를 쓸 수 없을 때 까닭을 내고 종료 코드 2 로 끝낸다."""
    print(message, file=sys.stderr)
    sys.exit(2)


def read_rows(path, needed):
    try:
        with open(path, newline="", encoding="utf-8-sig") as handle:
            reader = csv.DictReader(handle)
            rows, columns = list(reader), reader.fieldnames or []
    except OSError as error:
        stop(f"파일을 읽지 못했다: {path} ({error.strerror})")
    lacking = [column for column in needed if column not in columns]
    if lacking:
        stop(f"{path}: {', '.join(lacking)} 열이 없다")
    return rows, columns


def labels_by_person(path, column="label"):
    found = defaultdict(set)
    rows, columns = read_rows(path, ("id", "label"))
    for row in rows:
        value = (row.get(column) or "").strip()
        if value:
            found[(row["id"] or "").strip()].add(value)
    return found, columns


def clean(value):
    text = "" if value is None else str(value).strip()
    return "" if text.upper() in ("NONE", "NULL") else text


def rate(part, whole):
    return f"{round(100 * part / whole)}% ({part}/{whole})" if whole >= SMALL else f"{part}/{whole}"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("manifest")
    parser.add_argument("answers")
    parser.add_argument("judged", nargs="+")
    parser.add_argument("--rule")
    parser.add_argument("--labels")
    args = parser.parse_args()
    allowed = {code.strip() for code in (args.labels or "").split(",") if code.strip()}

    rows, _ = read_rows(args.manifest, ("id", "stratum", "status", "batch"))
    roster = {(row["id"] or "").strip(): row for row in rows}
    if len(roster) != len(rows) or "" in roster:
        stop(f"{args.manifest}: id 가 비었거나 겹친다")
    answers, columns = labels_by_person(args.answers)
    fine_answers = labels_by_person(args.answers, "fine")[0] if "fine" in columns else None
    rule = labels_by_person(args.rule)[0] if args.rule else None

    judged = {}
    for path in args.judged:
        try:
            with open(path, encoding="utf-8") as handle:
                lines = handle.read().splitlines()
        except OSError as error:
            stop(f"파일을 읽지 못했다: {path} ({error.strerror})")
        for number, line in enumerate(lines, 1):
            if not line.strip():
                continue
            try:
                row = json.loads(line)
                person = str(row["id"]).strip()
            except (ValueError, KeyError, TypeError):
                stop(f"{path} {number}줄: id 가 든 JSON 한 줄이 아니다")
            if person in judged:
                stop(f"{path} {number}줄: 같은 사람의 판정이 둘이다 ({person}). 다시 돌린 묶음은 새 출력만 준다")
            judged[person] = {"top1": clean(row.get("top1")), "fine": clean(row.get("top1_fine")),
                              "confidence": clean(row.get("confidence")).lower()}

    unknown = sorted(person for person in judged if person not in roster)
    off_list = Counter(one["top1"] for person, one in judged.items()
                       if person in roster and allowed and one["top1"] and one["top1"] not in allowed)
    strata = defaultdict(list)
    for person, row in roster.items():
        strata[(row["stratum"] or "").strip() or "(층 없음)"].append(person)
    print(f"# 백테스트 채점: 명단 {len(roster)}명, 층 {len(strata)}개")
    missing_total = 0

    for stratum, members in strata.items():
        people = [person for person in members if answers.get(person)]
        sent = [person for person in people if roster[person]["status"].strip() == "sent"]
        missing = [person for person in sent if person not in judged]
        missing_total += len(missing)
        labeled = [person for person in people if judged.get(person, {}).get("top1")]
        hits = [person for person in labeled if judged[person]["top1"] in answers[person]]
        print(f"\n## 층 {stratum}: 표본 {len(people)}명" + (f" (정답이 없어 뺀 사람 {len(members) - len(people)}명)" if len(members) != len(people) else ""))
        if not people:
            continue
        print(f"판정에 보낸 사람 {len(sent)}, 기록이 없어 보내지 않은 사람 {len(people) - len(sent)}, 판정 출력에서 빠진 사람 {len(missing)}")
        if missing:
            where = Counter(roster[person]["batch"].strip() or "(묶음 모름)" for person in missing)
            print("빠진 사람이 든 묶음: " + ", ".join(f"{batch} {count}명" for batch, count in sorted(where.items()))
                  + ". 다시 돌리기 전까지 아래 수치는 잠정값이다")
        print(f"판정률 {rate(len(labeled), len(people))}, 적중률 {rate(len(hits), len(labeled)) if labeled else '낸 라벨 없음'}")

        emitted = Counter(judged[person]["top1"] for person in labeled)
        hit = Counter(judged[person]["top1"] for person in hits)
        base = Counter(label for person in people for label in answers[person])
        print("\n| 라벨 | 낸 수 | 적중 | 적중률 | 기준선 | 배수 |\n|---|---|---|---|---|---|")
        for label in sorted(set(emitted) | set(base), key=lambda one: (-emitted[one], one)):
            lift = "-"
            if emitted[label] >= SMALL and base[label]:
                lift = f"{(hit[label] / emitted[label]) / (base[label] / len(people)):.1f}배"
            print(f"| {label} | {emitted[label]} | {hit[label]} | {rate(hit[label], emitted[label]) if emitted[label] else '-'} "
                  f"| {rate(base[label], len(people))} | {lift} |")

        print("\n| confidence | 낸 수 | 적중 | 적중률 |\n|---|---|---|---|")
        by_level = defaultdict(list)
        for person in labeled:
            level = judged[person]["confidence"]
            by_level[level if level in CONFIDENCE else "(값 없음)"].append(person)
        for level in CONFIDENCE + ["(값 없음)"]:
            if by_level[level]:
                good = sum(person in hits for person in by_level[level])
                print(f"| {level} | {len(by_level[level])} | {good} | {rate(good, len(by_level[level]))} |")

        if fine_answers is not None:
            with_fine = [person for person in labeled if judged[person]["fine"]]
            good = sum(judged[person]["fine"] in fine_answers.get(person, ()) for person in with_fine)
            print(f"\n세부 라벨: 낸 사람 {len(with_fine)}, 적중률 {rate(good, len(with_fine)) if with_fine else '-'}")

        if rule is not None:
            unlabeled = [person for person in people if person not in labeled]
            for name, group in (("표본 전체", people), ("LLM 이 라벨을 내지 않은 사람", unlabeled)):
                ruled = [person for person in group if rule.get(person)]
                good = sum(bool(rule[person] & answers[person]) for person in ruled)
                print(("\n" if group is people else "") + f"기존 규칙, {name} {len(group)}명: "
                      f"판정률 {rate(len(ruled), len(group)) if group else '-'}, 적중률 {rate(good, len(ruled)) if ruled else '-'}")

    problems = []
    if missing_total:
        problems.append(f"판정 출력에서 빠진 사람 {missing_total}명")
    if unknown:
        problems.append(f"명단에 없는 id {len(unknown)}개({', '.join(unknown[:5])})는 세지 않았다")
    if off_list:
        problems.append("--labels 밖의 라벨 " + ", ".join(f"{label} {count}건" for label, count in sorted(off_list.items())))
    if problems:
        print("\n고칠 곳: " + ". ".join(problems))
        sys.exit(1)


if __name__ == "__main__":
    main()
