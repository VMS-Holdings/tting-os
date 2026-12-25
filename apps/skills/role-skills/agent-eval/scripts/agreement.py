#!/usr/bin/env python3
"""검수 화면에서 받은 결과 JSON 으로 모델 라벨과 사람 판정의 일치를 센다.

    python3 agreement.py <결과.json> --model-field <export 의 키> [--correct-verdict <값>]
                         [--group-field sampling] [--skip-flag <표시>]... [--skip-verdict <값>]...

표본을 뽑은 방법(--group-field)별로 따로 센다. 방법이 다른 표본을 합친 일치율은 내지 않는다.
끝내지 않은 항목, 빼라고 한 표시나 판정의 항목, 모델 라벨이 없는 항목은 빼고 뺀 수를 적는다.

  --model-field      항목의 export 에서 모델 라벨이 든 키
  --correct-verdict  모델이 맞았는지를 물은 화면이면 맞음의 value. 다른 판정은 answer 를,
                     answer 가 없으면 그 판정의 value 를 사람의 라벨로 본다
  --group-field      표본을 뽑은 방법이 든 export 의 키 (기본 sampling)
  --skip-flag        켜져 있으면 세지 않을 표시의 field. 여러 번 쓸 수 있다
  --skip-verdict     세지 않을 판정의 value(정의 모호 같은). 여러 번 쓸 수 있다
"""
import argparse
import json
import sys
from collections import Counter, defaultdict

SMALL = 4  # 센 항목이 이보다 적으면 비율을 붙이지 않는다
RANKED = ["HIGH", "MEDIUM", "LOW"]


def rank(label):
    return (RANKED.index(label) if label in RANKED else len(RANKED), label)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("result")
    parser.add_argument("--model-field", required=True)
    parser.add_argument("--correct-verdict")
    parser.add_argument("--group-field", default="sampling")
    parser.add_argument("--skip-flag", action="append", default=[])
    parser.add_argument("--skip-verdict", action="append", default=[])
    args = parser.parse_args()
    try:
        with open(args.result, encoding="utf-8") as handle:
            rows = json.load(handle)["results"]
    except OSError as error:
        sys.exit(f"파일을 읽지 못했다: {args.result} ({error.strerror})")
    except (ValueError, KeyError, TypeError):
        sys.exit(f"검수 화면이 낸 결과 JSON 이 아니다: {args.result}")

    left_out = Counter()
    pairs = defaultdict(list)  # 표본을 뽑은 방법 -> [(모델 라벨, 사람 라벨)]
    for row in rows:
        extra = row.get("export") or {}
        model = str(extra.get(args.model_field, "")).strip()
        if not row.get("done"):
            left_out["끝내지 않음"] += 1
        elif any((row.get("flags") or {}).get(flag) for flag in args.skip_flag):
            left_out["표시로 뺌"] += 1
        elif row.get("verdict") in args.skip_verdict:
            left_out["판정으로 뺌"] += 1
        elif not model:
            left_out["모델 라벨 없음"] += 1
        else:
            if args.correct_verdict is None:
                human = row["verdict"]
            else:
                human = model if row["verdict"] == args.correct_verdict else (row.get("answer") or row["verdict"])
            pairs[str(extra.get(args.group_field, "") or "(표시 없음)")].append((model, str(human)))

    counted = sum(len(found) for found in pairs.values())
    print(f"항목 {len(rows)}개 가운데 {counted}개를 셌다. 뺀 것: "
          + (", ".join(f"{why} {n}" for why, n in left_out.items()) or "없음"))
    print("\n| 표본을 뽑은 방법 | 센 항목 | 일치 | 일치율 |\n|---|---|---|---|")
    for group in sorted(pairs):
        found = pairs[group]
        same = sum(model == human for model, human in found)
        rate = f"{round(100 * same / len(found))}% ({same}/{len(found)})" if len(found) >= SMALL else f"건수만 ({SMALL}건 미만)"
        print(f"| {group} | {len(found)} | {same} | {rate} |")
    if any(group != "blind_random" for group in pairs):
        print("\nblind_random 이 아닌 표본의 일치율은 그 표본 안에서만 맞는 값이다. 전체 정확도로 쓰지 않는다.")
    for group in sorted(pairs):
        found = pairs[group]
        models, humans = (sorted({pair[side] for pair in found}, key=rank) for side in (0, 1))
        cross = Counter(found)
        print(f"\n## {group}: 모델(세로) × 사람(가로)\n\n| | " + " | ".join(humans) + " |\n|---|" + "---|" * len(humans))
        for model in models:
            print(f"| {model} | " + " | ".join(str(cross[(model, human)]) for human in humans) + " |")


if __name__ == "__main__":
    main()
