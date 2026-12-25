#!/usr/bin/env python3
"""전체 비율의 변화를 구성 효과와 내부 효과로 나눈다.

    python3 scripts/mix_effect.py groups.csv

입력 CSV 는 머리줄이 있고 열은 group, n_prev, k_prev, n_cur, k_cur 다.
n 은 분모(진입 수), k 는 분자(전환 수), prev 는 앞 기간, cur 는 뒤 기간이다.
집단은 서로 겹치지 않고 합치면 전체가 되게 나눈다.

집단마다
  구성 효과 = (뒤 비중 − 앞 비중) × (그 집단의 앞 비율 − 전체의 앞 비율)
  내부 효과 = 뒤 비중 × (그 집단의 뒤 비율 − 앞 비율)
모든 집단의 두 값을 더하면 전체 비율의 변화와 같다.
앞 기간에 없던 집단은 앞 비율을 뒤 비율로 두어, 그 몫이 모두 구성 효과로 잡힌다.

마지막 줄의 밴드는 두 기간 전체 비율 차이의 표준오차 2배다.
입력이 잘못되면 까닭을 적고 종료 코드 2 로 끝난다.
"""
import csv
import math
import sys

COLUMNS = ("group", "n_prev", "k_prev", "n_cur", "k_cur")


def fail(message):
    print(f"mix_effect: {message}", file=sys.stderr)
    sys.exit(2)


def read_groups(path):
    try:
        handle = open(path, newline="", encoding="utf-8-sig")
    except OSError as error:
        fail(f"파일을 열지 못했다: {error}")
    groups = []
    with handle:
        reader = csv.DictReader(handle)
        fields = [name.strip() for name in reader.fieldnames or []]
        lacking = [name for name in COLUMNS if name not in fields]
        if lacking:
            fail(f"열이 없다: {', '.join(lacking)}")
        for line, raw in enumerate(reader, 2):
            row = {(key or "").strip(): (value or "").strip() for key, value in raw.items()}
            try:
                numbers = [float(row[name]) for name in COLUMNS[1:]]
            except ValueError:
                fail(f"{line}번째 줄: 숫자가 아닌 값이 있다")
            n_prev, k_prev, n_cur, k_cur = numbers
            if min(numbers) < 0 or k_prev > n_prev or k_cur > n_cur:
                fail(f"{line}번째 줄: 0 이상이고 k 가 n 을 넘지 않아야 한다")
            groups.append((row["group"] or f"{line}번째 줄", n_prev, k_prev, n_cur, k_cur))
    return groups


def fmt(value):
    return f"{value:,.0f}" if float(value).is_integer() else f"{value:,.1f}"


def pp(value):
    return f"{round(value, 2) + 0.0:+.2f}%p"   # -0.00 이 찍히지 않게 0.0 을 더한다


def main():
    if len(sys.argv) != 2 or sys.argv[1] in ("-h", "--help"):
        print(__doc__)
        sys.exit(0 if len(sys.argv) == 2 else 2)
    groups = read_groups(sys.argv[1])
    total_n_prev = sum(g[1] for g in groups)
    total_n_cur = sum(g[3] for g in groups)
    if not total_n_prev or not total_n_cur:
        fail("두 기간 모두 분모의 합이 0 보다 커야 한다")
    total_prev = sum(g[2] for g in groups) / total_n_prev
    total_cur = sum(g[4] for g in groups) / total_n_cur

    print("| 집단 | 비중 앞→뒤 | 비율 앞→뒤 | 구성 효과 | 내부 효과 |")
    print("|---|---|---|---|---|")
    mix_sum = rate_sum = 0.0
    for name, n_prev, k_prev, n_cur, k_cur in groups:
        share_prev, share_cur = n_prev / total_n_prev, n_cur / total_n_cur
        rate_cur = k_cur / n_cur if n_cur else None
        rate_prev = k_prev / n_prev if n_prev else rate_cur
        if rate_cur is None:
            rate_cur = rate_prev
        if rate_prev is None:      # 두 기간 모두 0 건인 집단
            continue
        mix = (share_cur - share_prev) * (rate_prev - total_prev) * 100
        rate = share_cur * (rate_cur - rate_prev) * 100
        mix_sum += mix
        rate_sum += rate
        shown_prev = f"{rate_prev * 100:.1f}% ({fmt(k_prev)}/{fmt(n_prev)})" if n_prev else "없음"
        shown_cur = f"{rate_cur * 100:.1f}% ({fmt(k_cur)}/{fmt(n_cur)})" if n_cur else "없음"
        print(f"| {name} | {share_prev * 100:.1f}% → {share_cur * 100:.1f}% | {shown_prev} → {shown_cur} | "
              f"{pp(mix)} | {pp(rate)} |")
    width = 2 * math.sqrt(total_prev * (1 - total_prev) / total_n_prev
                          + total_cur * (1 - total_cur) / total_n_cur) * 100
    gap = (total_cur - total_prev) * 100
    print()
    print(f"전체 {total_prev * 100:.2f}% → {total_cur * 100:.2f}%: {pp(gap)} (밴드 ±{width:.2f}%p) "
          f"= 구성 효과 {pp(mix_sum)} + 내부 효과 {pp(rate_sum)}")


if __name__ == "__main__":
    main()
