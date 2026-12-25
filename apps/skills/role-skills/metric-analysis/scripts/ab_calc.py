#!/usr/bin/env python3
"""A/B 실험의 최소 검출 효과(MDE), 필요 표본, 두 비율의 차이를 늘 같은 식으로 계산한다.

    python3 scripts/ab_calc.py mde   --base 0.20 --eligible 2000 --reach 0.30 --share 0.5 --expected 0.03
    python3 scripts/ab_calc.py mde   --base 0.20 --n 300
    python3 scripts/ab_calc.py size  --base 0.20 --mde 0.03 --per-day 40
    python3 scripts/ab_calc.py ztest --control 124/40120 --variant 183/39870 --variant 96/18900

mde    지금 표본으로 잡아낼 수 있는 최소 차이를 낸다.
       --n 은 집단당 표본이다. 두 집단의 크기가 다르면 300:2700 처럼 둘을 준다.
       --n 대신 --eligible(명목 대상자 수) --reach(도달률) --share(한 집단의 배분 비율)를 주면 셋을 곱해 쓴다.
       --expected(기대 효과)를 주면 MDE 와 견줘 실험할 만한지 적는다.
size   차이 --mde 를 잡는 데 필요한 집단당 표본을 낸다.
       --per-day(하루에 한 집단에 쌓이는 표본)를 주면 걸리는 날수도 낸다.
ztest  대조안과 안마다의 비율 차이를 두 비율 z 검정으로 본다. 값은 「전환/표본」이다.
       노출이 없던 안은 0/0 으로 준다. --names 로 안의 이름을 쉼표로 줄 수 있다(대조안부터).

비율은 0.2 나 20% 로 적는다. 차이(--expected, --mde)는 %p 를 같은 방식으로 적는다(0.03 = 3%p).
수에는 2,100 처럼 자릿수 쉼표를 넣어도 된다.
비율 지표(전환율, 클릭률)에만 쓴다. 금액이나 횟수의 평균에는 이 식이 맞지 않는다.
전환은 좋은 쪽 사건으로 센다. 해지율처럼 낮을수록 좋은 지표는 유지한 수를 전환으로 넣는다.

식 (p 는 기준 비율, n 은 집단당 표본)
  k        = z(1 - α/2) + z(검정력).  기본값 α=0.05 양측, 검정력 0.8 이면 2.80
  MDE      = k × √( p(1-p) × (1/n1 + 1/n2) )
  필요 n   = 2 × p(1-p) × (k / MDE)²
  z        = (p2 - p1) / √( p̄(1-p̄) × (1/n1 + 1/n2) ),  p̄ = (x1 + x2) / (n1 + n2)
  표기     |z| 1.96 이상 「확실」, 1.64 이상 「차이 있음」, 1.0 이상 「방향만 보임」, 그 아래 「오차 안」
           찍히는 z(소수 둘째 자리)로 정한다. ztest 의 MDE 는 양측 α=0.05, 검정력 0.8 로 낸다.

입력이 잘못되면 까닭을 적고 종료 코드 2 로 끝난다.
"""
import argparse
import math
import sys
from statistics import NormalDist

NORMAL = NormalDist()
SURE, ADOPT, HINT = 1.96, 1.64, 1.0   # 채택과 연장을 가르는 |z| 문턱
MIN_CONVERSIONS = 50                   # 전환이 이보다 적은 안이 낀 비교는 채택 전에 근거를 적는다
UNEVEN = 0.5                           # 표본이 가장 큰 안의 이 비율 이하면 균등 배정이 깨진 것으로 본다
ALPHA, POWER = 0.05, 0.8               # mde 와 size 의 기본값이자 ztest 가 MDE 를 낼 때 쓰는 값


def fail(message):
    print(f"ab_calc: {message}", file=sys.stderr)
    sys.exit(2)


def rate(text, name, whole_ok=False):
    raw = text.strip().lower()
    for unit in ("%p", "%"):
        if raw.endswith(unit):
            raw, scale = raw[: -len(unit)], 100.0
            break
    else:
        scale = 1.0
    try:
        value = float(raw) / scale
    except ValueError:
        fail(f"{name}: 숫자가 아니다 ({text})")
    if not (0 < value < 1 or (whole_ok and value == 1)):
        fail(f"{name}: 0 과 1 사이여야 한다. 20% 는 0.2 나 20% 로 적는다 ({text})")
    return value


def count(text, name, zero_ok=False):
    try:
        value = float(text.replace(",", "").replace("_", ""))
    except ValueError:
        fail(f"{name}: 숫자가 아니다 ({text})")
    if not math.isfinite(value):
        fail(f"{name}: 숫자가 아니다 ({text})")
    if value < 0 or (value == 0 and not zero_ok):
        fail(f"{name}: 0 보다 커야 한다 ({text})")
    return value


def multiplier(alpha, power):
    if not 0 < alpha < 1 or not 0 < power < 1:
        fail("--alpha 와 --power 는 0 과 1 사이여야 한다")
    return NORMAL.inv_cdf(1 - alpha / 2) + NORMAL.inv_cdf(power)


def assumption(alpha, power):
    return f"두 집단의 비율 비교, 양측 α={alpha:g}, 검정력 {power * 100:g}% (k={multiplier(alpha, power):.2f})"


def pct(value):
    """비율을 % 로 적는다. 5% 아래는 소수 셋째 자리까지 쓴다."""
    return f"{value * 100:.3f}%" if abs(value) < 0.05 else f"{value * 100:.2f}%"


def points(value):
    return f"{value * 100:.3f}%p" if abs(value) < 0.01 else f"{value * 100:.2f}%p"


def whole(value):
    """수를 적는다. 정수가 아니면 소수 첫째 자리까지 쓴다."""
    return f"{value:,.0f}" if float(value).is_integer() else f"{value:,.1f}"


def detectable(p, n1, n2, k):
    return k * math.sqrt(p * (1 - p) * (1 / n1 + 1 / n2))


def needed(p, effect, k):
    return math.ceil(2 * p * (1 - p) * (k / effect) ** 2)


def run_mde(args):
    p = rate(args.base, "--base")
    k = multiplier(args.alpha, args.power)
    if args.n:
        if args.eligible or args.reach or args.share:
            fail("--n 과 --eligible, --reach, --share 는 함께 주지 않는다. --n 은 도달률을 이미 곱한 표본이다")
        parts = [count(part, "--n") for part in args.n.split(":")]
        if len(parts) > 2:
            fail("--n 은 하나(두 집단이 같을 때)나 300:2700 처럼 둘(다를 때)을 준다")
        n1, n2 = parts[0], parts[-1]
        source = "" if n1 == n2 else f" (다른 집단 {whole(n2)})"
    elif args.eligible and args.reach and args.share:
        eligible = count(args.eligible, "--eligible")
        reach, share = rate(args.reach, "--reach", whole_ok=True), rate(args.share, "--share")
        n1 = n2 = eligible * reach * share
        source = f" (명목 대상 {whole(eligible)} × 도달률 {reach * 100:g}% × 배분 {share * 100:g}%)"
    else:
        fail("--n 을 주거나 --eligible, --reach, --share 셋을 함께 준다")
    mde = detectable(p, n1, n2, k)
    print(f"집단당 표본  {whole(n1)}{source}")
    print(f"기준 비율    {pct(p)}")
    print(f"MDE          ±{points(mde)} (기준 비율의 ±{mde / p * 100:.1f}%)")
    print(f"가정         {assumption(args.alpha, args.power)}")
    if args.expected:
        effect = rate(args.expected, "--expected")
        need = needed(p, effect, k)
        times = (mde / effect) ** 2
        if n1 == n2:
            print(f"기대 효과    {points(effect)}. 이 차이를 잡으려면 집단당 {whole(need)} 이 필요하다"
                  f" (지금 표본의 {times:.1f}배)")
        else:
            print(f"기대 효과    {points(effect)}. 이 차이를 잡으려면 지금 배분 그대로 두 집단 모두 지금의 {times:.1f}배가 필요하다")
        if mde > effect:
            print("결론         MDE 가 기대 효과보다 크다. 이 표본으로는 실험하지 않는다")
        else:
            print("결론         MDE 가 기대 효과 이하다. 검정력 관문을 통과한다")


def run_size(args):
    p, effect = rate(args.base, "--base"), rate(args.mde, "--mde")
    need = needed(p, effect, multiplier(args.alpha, args.power))
    print(f"집단당 필요 표본  {whole(need)} (기준 비율 {pct(p)} 에서 ±{points(effect)} 를 잡을 때)")
    print(f"가정              {assumption(args.alpha, args.power)}, 두 집단의 크기 같음")
    if args.per_day:
        daily = count(args.per_day, "--per-day")
        days = math.ceil(need / daily)
        note = " 한 주를 온전히 담도록 7일로 잡는다." if days < 7 else ""
        print(f"기간              하루에 집단당 {whole(daily)} 이 쌓이면 {days}일.{note}")


def arm(text, name):
    parts = text.split("/")
    if len(parts) != 2:
        fail(f"{name}: 「전환/표본」으로 적는다. 예: 124/40120 ({text})")
    x, n = count(parts[0], name, zero_ok=True), count(parts[1], name, zero_ok=True)
    if x > n:
        fail(f"{name}: 전환이 표본보다 크다. 「전환/표본」 순서로 적는다 ({text})")
    return n, x


def label(z):
    size = abs(z)
    if size >= SURE:
        return "확실"
    if size >= ADOPT:
        return "차이 있음"
    if size >= HINT:
        return "방향만 보임"
    return "오차 안"


def run_ztest(args):
    arms = [arm(args.control, "--control")] + [arm(text, "--variant") for text in args.variant]
    names = args.names.split(",") if args.names else ["대조안"] + [f"안{i}" for i in range(1, len(arms))]
    if len(names) != len(arms):
        fail(f"--names 의 이름 수({len(names)})가 안의 수({len(arms)})와 다르다")
    k = multiplier(ALPHA, POWER)
    n0, x0 = arms[0]
    if n0 == 0:
        fail("--control: 대조안의 표본이 0 이다. 견줄 수 없다")
    p0 = x0 / n0
    notes, unresolved = [], False
    print("| 안 | 표본 | 전환 | 비율 | 대조안 대비 | z | p(양측) | 표기 |")
    print("|---|---|---|---|---|---|---|---|")
    print(f"| {names[0]} | {whole(n0)} | {whole(x0)} | {pct(p0)} | | | | |")
    for name, (n, x) in zip(names[1:], arms[1:]):
        if n == 0:
            print(f"| {name} | 0 | 0 | | | | | 노출 없음 |")
            notes.append(f"{name}: 노출이 없었다. 견주지 않고 그 사실을 적는다.")
            continue
        p = x / n
        pooled = (x0 + x) / (n0 + n)
        error = math.sqrt(pooled * (1 - pooled) * (1 / n0 + 1 / n))
        if error == 0:
            print(f"| {name} | {whole(n)} | {whole(x)} | {pct(p)} | | | | 계산 불가 |")
            notes.append(f"{name}: 두 안 모두 전환이 0 이거나 전부라 z 를 낼 수 없다.")
            continue
        z = (p - p0) / error
        p_value = 2 * (1 - NORMAL.cdf(abs(z)))
        z = round(z, 2)
        shown = "<0.0001" if p_value < 0.0001 else f"{p_value:.4f}"
        relative = f"{(p / p0 - 1) * 100:+.1f}%" if p0 else ""
        print(f"| {name} | {whole(n)} | {whole(x)} | {pct(p)} | {relative} ({(p - p0) * 100:+.3f}%p) | "
              f"{z:+.2f} | {shown} | {label(z)} |")
        if z <= -HINT:
            notes.append(f"{name}: 대조안보다 낮은 쪽이다. 채택 후보가 못 된다.")
        elif ADOPT <= z < SURE:
            notes.append(f"{name}: 채택 문턱({ADOPT})은 넘었고 {SURE} 에는 못 미친다. 요약에 경계선이라고 적는다.")
        elif HINT <= z < ADOPT:
            notes.append(f"{name}: 같은 비율이 이어진다고 가정하면 표본이 지금의 {(ADOPT / z) ** 2:.1f}배일 때 "
                         f"|z| 가 {ADOPT} 에 닿는다.")
        if abs(z) < ADOPT:
            unresolved = True
            notes.append(f"{name}: 이 표본으로 잡아낼 수 있는 최소 차이(MDE)는 ±{points(detectable(pooled, n0, n, k))} 다. "
                         f"기대 효과가 이보다 작으면 「효과 없음」이라 쓰지 않고 「판정 불가」라고 쓴다.")
    if unresolved:
        notes.append(f"MDE 의 가정: {assumption(ALPHA, POWER)}")
    largest = max(n for n, _ in arms)
    for name, (n, x) in zip(names, arms):
        if 0 < n <= largest * UNEVEN:
            notes.append(f"{name}: 표본이 가장 큰 안의 {n / largest * 100:.0f}% 다. 균등하게 나눈 실험이면 배정이 깨진 것이다. "
                         f"원인을 가른 뒤 견준다.")
    low = [f"{name} {whole(x)}건" for name, (n, x) in zip(names, arms) if n > 0 and x < MIN_CONVERSIONS]
    if low:
        notes.append(f"전환이 {MIN_CONVERSIONS}건에 못 미치는 안이 있다({', '.join(low)}). 채택하려면 근거를 요약에 적는다.")
    if notes:
        print()
        for note in notes:
            print(f"- {note}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command")
    shared = argparse.ArgumentParser(add_help=False)
    shared.add_argument("--alpha", type=float, default=ALPHA, help="유의수준, 양측 (기본 0.05)")
    shared.add_argument("--power", type=float, default=POWER, help="검정력 (기본 0.8)")

    mde = commands.add_parser("mde", parents=[shared], help="지금 표본으로 잡아낼 수 있는 최소 차이")
    mde.add_argument("--base", required=True, help="기준 비율")
    mde.add_argument("--n", help="집단당 표본. 두 집단이 다르면 300:2700")
    mde.add_argument("--eligible", help="명목 대상자 수")
    mde.add_argument("--reach", help="도달률")
    mde.add_argument("--share", help="한 집단의 배분 비율")
    mde.add_argument("--expected", help="기대 효과 (%%p)")
    mde.set_defaults(run=run_mde)

    size = commands.add_parser("size", parents=[shared], help="차이를 잡는 데 필요한 집단당 표본")
    size.add_argument("--base", required=True, help="기준 비율")
    size.add_argument("--mde", required=True, help="잡아내려는 차이 (%%p)")
    size.add_argument("--per-day", help="하루에 한 집단에 쌓이는 표본")
    size.set_defaults(run=run_size)

    ztest = commands.add_parser("ztest", help="대조안과 안마다의 비율 차이")
    ztest.add_argument("--control", required=True, help="대조안의 전환/표본")
    ztest.add_argument("--variant", required=True, action="append", help="안의 전환/표본. 여러 번 줄 수 있다")
    ztest.add_argument("--names", help="안의 이름. 대조안부터 쉼표로")
    ztest.set_defaults(run=run_ztest)

    args = parser.parse_args()
    if not args.command:
        print(__doc__)
        sys.exit(2)
    args.run(args)


if __name__ == "__main__":
    main()
