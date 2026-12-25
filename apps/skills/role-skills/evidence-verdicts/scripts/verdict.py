#!/usr/bin/env python3
"""진단에서 나오는 수치 판정을 암산 없이 낸다.

    python3 verdict.py compare --now 0.395 --base 0.19 --ratio 2 --value 0.5
    python3 verdict.py streak --line 0.8 --need 2 0.5 0.9 - 0.95 1.1
    python3 verdict.py robust --obs 82 100 104 98 110 96 102 99 105
    python3 verdict.py tier --tiers 1:4,4:16,8:32,16:64 --current 16 \\
        --cpu-peak 6.2 --mem-peak 20.5 --hours 24 --points 40

값이 없는 자리에는 - 를 쓴다. 값이 없어 낼 수 없는 판정은 「확인 불가」로 나온다.
표준 라이브러리만 쓰고 네트워크를 쓰지 않는다.
"""
import argparse
import sys
from decimal import ROUND_DOWN, ROUND_HALF_EVEN, Decimal, InvalidOperation
from statistics import median

MISSING = {"", "-", "nan", "none", "null"}


def num(text):
    """숫자는 Decimal 로, 빈 값 표시는 None 으로 돌려준다."""
    if text is None or text.strip().lower() in MISSING:
        return None
    try:
        value = Decimal(text.strip())
    except InvalidOperation:
        sys.exit(f"숫자가 아니다: {text}")
    if not value.is_finite():
        sys.exit(f"숫자가 아니다: {text}")
    return value


def show(value, places=None, rounding=ROUND_DOWN):
    """끝자리 0 을 뗀 표기. 기본은 버림이라 문턱에 못 미친 값이 문턱처럼 보이지 않는다."""
    if places is not None:
        value = value.quantize(Decimal(1).scaleb(-places), rounding=rounding)
    text = format(value, "f")
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    return "0" if text in ("-0", "") else text


def unknown(reason):
    print(f"판정: 확인 불가 ({reason})")


def compare(args):
    now, base = num(args.now), num(args.base)
    ratio, value, delta = num(args.ratio), num(args.value), num(args.delta)
    if ratio is None and value is None and delta is None:
        sys.exit("--ratio, --value, --delta 가운데 하나는 있어야 한다")
    if now is None:
        return unknown("지금 값이 없다")
    if base is None and (ratio is not None or delta is not None):
        return unknown("기준선 값이 없다")
    if ratio is not None and base == 0 and value is None and delta is None:
        return unknown("기준선이 0 인데 크기나 차이의 하한이 없다")
    up = not args.down
    sign = ">=" if up else "<="
    head = f"지금 {show(now)}"
    if base is not None:
        head += f", 기준 {show(base)}"
        if base != 0:
            head += f", 배수 {show(now / base, 3)}"
    print(head)
    checks = []
    if ratio is not None and base == 0:
        # 0 으로 나눈 배수는 없다. 0 에서 생겨난 값만 배수 조건을 채운 것으로 보고 하한이 가른다.
        checks.append(("배수: 기준이 0 이라 배수를 낼 수 없다. 0 에서 늘었는지만 본다", up and now > 0))
    elif ratio is not None:
        bound = ratio * base
        met = now >= bound if up else now <= bound
        checks.append((f"배수: {show(now)} {sign} {show(ratio)} x {show(base)} (= {show(bound)})", met))
    if value is not None:
        met = now >= value if up else now <= value
        checks.append((f"크기: {show(now)} {sign} {show(value)}", met))
    if delta is not None:
        moved = now - base if up else base - now
        word = "늘어난 양" if up else "줄어든 양"
        checks.append((f"차이: {word} {show(moved)} >= {show(delta)}", moved >= delta))
    for text, met in checks:
        print(f"- {text}  {'충족' if met else '미충족'}")
    passed = sum(1 for _, met in checks if met)
    if passed == len(checks):
        print("판정: 이상")
    else:
        print(f"판정: 정상 (조건 {len(checks)}개 가운데 {passed}개 충족)")


def streak(args):
    line = num(args.line)
    if line is None:
        sys.exit("--line 에 숫자를 준다")
    values = [num(v) for v in args.values]
    hits = [None if v is None else (v < line if args.below else v > line) for v in values]
    empty = hits.count(None)
    word = "미달" if args.below else "초과"
    print(f"버킷 {len(hits)}개: {word} {hits.count(True)}개, 빈 버킷 {empty}개")
    if empty == len(hits):
        return unknown("모든 버킷이 비었다")
    runs, start = [], None
    for index, hit in enumerate(hits + [False], 1):
        if hit and start is None:
            start = index
        elif not hit and start is not None:
            runs.append((start, index - 1))
            start = None
    longest = max((end - begin + 1 for begin, end in runs), default=0)
    kept = [(begin, end) for begin, end in runs if end - begin + 1 >= args.need]
    print(f"가장 긴 연속 {word}: {longest}개")
    if kept:
        spans = ", ".join(f"{begin}~{end}번째" for begin, end in kept)
        print(f"{args.need}개 이상 이어진 구간: {spans}")
        print(f"첫 구간 시작: {kept[0][0]}번째" + (" (첫 값부터 구간 안)" if kept[0][0] == 1 else ""))
        inside = kept[-1][1] == len(hits)
        print(f"마지막 구간 끝: {kept[-1][1]}번째" + (" (마지막 값까지 구간 안)" if inside else ""))
    if empty:
        print("빈 버킷은 연속을 끊는다. 그 구간은 미측정으로 적는다.")
    if kept:
        print(f"판정: 이상 ({args.need}개 이상 연속 {word})")
    else:
        print(f"판정: 정상 ({args.need}개 이상 이어진 {word} 없음)")


def robust(args):
    base = [v for v in (num(v) for v in args.values) if v is not None]
    print(f"기준 표본 {len(base)}개 (빈 값 {len(args.values) - len(base)}개)")
    if len(base) < 4:
        return unknown("기준 표본이 4개에 못 미친다")
    mid = median(base)
    mad = median([abs(v - mid) for v in base])
    floor = num(args.min_delta) or Decimal(0)
    width = max(3 * mad, floor)
    print(f"중앙값 {show(mid)}, MAD {show(mad)}, 3 x MAD = {show(3 * mad)}")
    print(f"이탈 선: 중앙값 ± max(3 x MAD, 최소 폭 {show(floor)}) = 위 {show(mid + width)}, 아래 {show(mid - width)}")
    obs = num(args.obs)
    if obs is None:
        return
    diff = obs - mid
    line = f"관측 {show(obs)}: 차이 {show(diff)}"
    if mid != 0:
        line += f", 중앙값 대비 {show(diff / mid * 100, 1, ROUND_HALF_EVEN)}%"
    print(line)
    if mad == 0:
        print("강건 z: MAD 가 0 이라 낼 수 없다")
    else:
        print(f"강건 z {show(diff / (Decimal('1.4826') * mad), 2, ROUND_HALF_EVEN)}  (차이 / (1.4826 x MAD))")
    recent = median(base[: args.recent])
    if recent != 0:
        pct = show((obs - recent) / recent * 100, 1, ROUND_HALF_EVEN)
        print(f"최근 {min(args.recent, len(base))}개 중앙값 {show(recent)} 대비 {pct}%")
    if mid > 0:
        root = mid.sqrt()
        print(f"포아송 폭 √중앙값 = {show(root, 2, ROUND_HALF_EVEN)}, 차이는 폭의 {show(abs(diff) / root, 2)}배")


def tier(args):
    tiers = []
    for item in args.tiers.split(","):
        cores, _, memory = item.partition(":")
        tiers.append((num(cores), num(memory)))
    if not tiers or any(c is None or m is None for c, m in tiers):
        sys.exit("--tiers 는 코어:메모리 쌍을 쉼표로 잇는다. 예: 1:4,4:16,8:32")
    tiers.sort()
    current = num(args.current)
    sizes = dict(tiers)
    if current not in sizes:
        sys.exit(f"--current {args.current} 가 --tiers 에 없다")
    cpu, mem, hours, points = num(args.cpu_peak), num(args.mem_peak), num(args.hours), num(args.points)
    cpu_room, mem_room = num(args.cpu_room), num(args.mem_room)
    if cpu_room is None or mem_room is None:
        sys.exit("--cpu-room 과 --mem-room 에는 숫자를 준다")
    if hours is None or hours < 24:
        seen = "관측 시간을 모른다" if hours is None else f"관측 {show(hours)}시간"
        return unknown(f"{seen}. 24시간 이상을 본 뒤에 판정한다")
    if cpu is None and mem is None:
        return print("판정: 제외 (미측정. 결과에 없는 것은 사용량 0 이 아니다)")
    if points is not None and points <= 1:
        return print("판정: 제외 (데이터 부족. 유효 표본이 1점 이하다)")
    if mem is None:
        return print("판정: 제외 (데이터 부족. Mem peak 가 없어 상향도 하향도 보류한다)")
    fit = [(c, m) for c, m in tiers if (cpu is None or cpu <= c * cpu_room) and mem <= m * mem_room]
    need = f"Mem peak {show(mem)} <= 메모리 x {show(mem_room)}"
    if cpu is not None:
        need = f"CPU peak {show(cpu)} <= 코어 x {show(cpu_room)}, " + need
    print(f"조건: {need}")
    if points is None:
        print("유효 표본 수(--points)를 받지 못했다. 사실상 1점이면 데이터 부족으로 제외한다")
    if not fit:
        return print("판정: 제외 (잡 분할 필요. 가장 큰 티어에도 들어가지 않는다)")
    cores, memory = fit[0]
    print(f"맞는 가장 작은 티어: {show(cores)}코어 (CPU 한도 {show(cores * cpu_room)}, Mem 한도 {show(memory * mem_room)})")
    if cores < current:
        note = " (CPU 미측정. 메모리만으로 낸 값이라 사람이 정한다)" if cpu is None else ""
        print(f"판정: 하향 {show(current)} → {show(cores)}{note}")
    elif cores == current:
        print("판정: 유지 (이미 적정)")
    elif mem > sizes[current] * mem_room:
        print(f"판정: 상향 {show(current)} → {show(cores)} (Mem peak 가 현재 티어 메모리의 {show(mem_room * 100)}% 를 넘는다)")
    else:
        print("판정: 유지 (이미 적정. CPU 는 상한에서 잘린 값이라 상향 근거가 못 된다)")


def main():
    parser = argparse.ArgumentParser(description="진단 수치 판정")
    sub = parser.add_subparsers(dest="command", required=True)

    p = sub.add_parser("compare", help="기준선 대비 배수, 크기, 차이 조건을 모두 채우는지")
    p.add_argument("--now", required=True)
    p.add_argument("--base", default="-")
    p.add_argument("--ratio", help="지금 >= 배수 x 기준 (--down 이면 <=)")
    p.add_argument("--value", help="지금 >= 크기 (--down 이면 <=)")
    p.add_argument("--delta", help="늘어난 양 >= 차이 (--down 이면 줄어든 양)")
    p.add_argument("--down", action="store_true", help="줄어드는 쪽을 이상으로 본다")
    p.set_defaults(run=compare)

    p = sub.add_parser("streak", help="선을 넘은 버킷이 연속으로 이어진 구간")
    p.add_argument("--line", required=True)
    p.add_argument("--need", type=int, default=2, help="이상으로 보는 연속 개수 (기본 2)")
    p.add_argument("--below", action="store_true", help="선 아래로 내려간 버킷을 센다")
    p.add_argument("values", nargs="+", help="시간 순서의 값. 빈 버킷은 -")
    p.set_defaults(run=streak)

    p = sub.add_parser("robust", help="중앙값, MAD, 강건 z")
    p.add_argument("--obs", help="견줄 관측값")
    p.add_argument("--recent", type=int, default=4, help="최근 몇 개의 중앙값과도 견줄지 (기본 4)")
    p.add_argument("--min-delta", default="0", help="이탈 선의 최소 폭. 기준선이 평평한 0 일 때 준다")
    p.add_argument("values", nargs="+", help="기준 값. 최근 것부터 적는다")
    p.set_defaults(run=robust)

    p = sub.add_parser("tier", help="실측 peak 에 맞는 가장 작은 자원 티어")
    p.add_argument("--tiers", required=True, help="코어:메모리 쌍. 예: 1:4,4:16,8:32")
    p.add_argument("--current", required=True, help="지금 티어의 코어 수")
    p.add_argument("--cpu-peak", default="-")
    p.add_argument("--mem-peak", default="-", help="--tiers 의 메모리와 같은 단위")
    p.add_argument("--hours", default="-", help="관측한 시간")
    p.add_argument("--points", default="-", help="유효 표본 수")
    p.add_argument("--cpu-room", default="1.2", help="CPU peak 허용 배수 (기본 1.2)")
    p.add_argument("--mem-room", default="0.9", help="Mem peak 허용 비율 (기본 0.9)")
    p.set_defaults(run=tier)

    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
