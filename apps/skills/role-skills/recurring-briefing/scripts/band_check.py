#!/usr/bin/env python3
"""판정일의 값을 같은 요일 기준선에 대어 판정한다. 행이 없는 칸은 0 으로 채워 끊긴 항목을 드러낸다.

    python3 scripts/band_check.py daily.csv --day 2026-11-08 --items search,cart,checkout

입력 CSV 는 머리줄이 있고 열은 date(YYYY-MM-DD), item, count 다.
done 열이 있으면 done/count 를 비율로 보고 최근 7일과 직전 7일을 견준다.

--day    판정할 날. 값이 다 쌓인 마지막 날(보통 어제)을 직접 준다. 그 뒤의 행은 덜 쌓인 날이라 뺀다.
--items  항목 목록에 적어 둔 이름. 기간 내내 행이 하나도 없는 항목도 0 으로 나온다.
--floor  항목 목록에 적어 둔 평소 폭. search=3,cart=2.5 처럼 항목=퍼센트 를 쉼표로 준다.
         그 항목의 밴드는 기준(같은 요일 중앙값, 주간은 직전 7일 합)의 그 퍼센트보다 좁아지지 않는다.

격자는 판정일에서 28일 앞(자료가 더 짧으면 자료의 첫날)부터 판정일까지다.
어느 항목에도 행이 없는 날은 조회가 그날을 담지 않은 것일 수 있어 0 으로 보지 않는다. 기준선에서 빼고,
그날이 낀 주간 합계와 비율은 판정 불가로 둔다. 「최근 7일」 칸에는 ? 로 찍는다. 판정일이 그런 날이면 맨 위에 알린다.

규모 판정 (기준선은 판정일 앞 4주의 같은 요일 값, 최대 4개의 중앙값)
  끊김       판정일이 0 인데 같은 요일 중앙값은 0 보다 크다. 최근 7일이 모두 0 인데 그 앞에 값이 있던 항목,
             목록에 있는데 격자 안에 값이 없는 항목도 끊김이다
  급감       판정일이 중앙값의 절반 이하다
  밴드 밖    판정일과 중앙값의 차이가 밴드를 넘는다. 밴드는 2√중앙값 과 평소 폭 가운데 넓은 쪽이다
  정상       그 안이다
  판정 불가  같은 요일 값이 3개 미만이거나, 같은 요일 중앙값이 0 인데 판정일에는 값이 있다
주간 판정: 최근 7일 합과 직전 7일 합의 차이가 2√(두 주의 합) 과 평소 폭 가운데 넓은 쪽을 넘으면 밴드 밖.
          두 주가 다 흔들리므로 둘을 다 넣는다.
비율 판정: 두 주의 비율 차이가 표준오차의 2배를 넘으면 밴드 밖, 아니면 차이 없음.
          어느 한 주의 분모가 20 미만이면 표본 작음.
경계: 규모 판정이 급감이나 밴드 밖인 항목, 주간 판정이 밴드 밖인 항목(끊김은 뺀다)만 본다.
      어느 날부터 뒤(2~7일)의 합을 한 주 전 같은 요일들의 합과 견줘, 차이가 가장 큰 날을 적는다.
      그 차이가 2√(앞 합) 을 넘을 때만 적는다. 어느 항목에도 행이 없는 날이 격자에 있으면 적지 않는다.

건수(사람, 이벤트, 발송)를 세는 값에만 쓴다. 금액이나 평균에는 √N 밴드가 맞지 않는다.
입력이 잘못되면 까닭을 적고 종료 코드 2 로 끝난다.
"""
import argparse
import csv
import math
import statistics
import sys
from datetime import date, timedelta

WEEKDAYS = "월화수목금토일"
MIN_BASE = 3   # 같은 요일 값이 이보다 적으면 판정하지 않는다
SMALL_N = 20   # 이보다 작은 분모의 비율은 읽지 않는다


def fail(message):
    print(f"band_check: {message}", file=sys.stderr)
    sys.exit(2)


def number(text, where):
    try:
        value = float(text)
    except (TypeError, ValueError):
        fail(f"{where}: 숫자가 아니다: {text!r}")
    if not 0 <= value < math.inf:
        fail(f"{where}: 0 이상의 수여야 한다: {text!r}")
    return value


def read_cells(path, day):
    """{(item, date): [count, done]}, done 열이 있는지, 뺀 행 수, 더한 행 수를 돌려준다."""
    cells, later, merged = {}, 0, 0
    try:
        handle = open(path, newline="", encoding="utf-8-sig")
    except OSError as error:
        fail(f"파일을 열지 못했다: {error}")
    with handle:
        reader = csv.DictReader(handle)
        fields = [name.strip() for name in reader.fieldnames or []]
        lacking = [name for name in ("date", "item", "count") if name not in fields]
        if lacking:
            fail(f"열이 없다: {', '.join(lacking)} (있는 열: {', '.join(fields) or '없음'})")
        has_done = "done" in fields
        for line, raw in enumerate(reader, 2):
            row = {(key or "").strip(): (value or "").strip() for key, value in raw.items()}
            try:
                when = date.fromisoformat(row["date"])
            except ValueError:
                fail(f"{line}번째 줄: 날짜는 YYYY-MM-DD 로 쓴다: {row['date']!r}")
            if not row["item"]:
                fail(f"{line}번째 줄: item 이 비었다")
            if when > day:
                later += 1
                continue
            count = number(row["count"], f"{line}번째 줄 count")
            done = number(row["done"], f"{line}번째 줄 done") if has_done else 0.0
            cell = cells.get((row["item"], when))
            if cell is None:
                cells[(row["item"], when)] = [count, done]
            else:
                merged += 1
                cell[0] += count
                cell[1] += done
    return cells, has_done, later, merged


def fmt(value):
    return f"{value:,.0f}" if float(value).is_integer() else f"{value:,.1f}"


def signed(value):
    return f"{round(value, 1) + 0.0:+.1f}"   # -0.0 이 찍히지 않게 0.0 을 더한다


def change(new, old):
    return "-" if not old else f"{signed((new - old) / old * 100)}%"


def spans(days):
    """이어진 날짜를 '11-05~11-08' 꼴로 묶는다."""
    out = []
    for day in days:
        if out and (day - out[-1][1]).days == 1:
            out[-1][1] = day
        else:
            out.append([day, day])
    return ", ".join(f"{a:%m-%d}" if a == b else f"{a:%m-%d}~{b:%m-%d}" for a, b in out)


def odd_zeros(days, series):
    """같은 요일의 다른 날에는 값이 있는데 그날만 0 인 날. 판정일은 빼고 본다."""
    found = []
    for i, value in enumerate(series[:-1]):
        others = [series[j] for j in range(i % 7, len(series), 7) if j != i]
        if value == 0 and others and statistics.median(others) > 0:
            found.append(days[i])
    return found


def level_shift(series):
    """같은 요일끼리 견준 차이가 가장 큰 경계의 (자리, 뒤 일수, 앞 합, 뒤 합). 밴드를 넘는 경계가 없으면 None."""
    best, top = None, 2.0
    for cut in range(7, len(series) - 1):
        span = min(7, len(series) - cut)
        after, before = sum(series[cut:cut + span]), sum(series[cut - 7:cut - 7 + span])
        if before > 0 and abs(after - before) / math.sqrt(before) > top:
            best, top = (cut, span, before, after), abs(after - before) / math.sqrt(before)
    return best


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("csv_path", help="date,item,count[,done] 열을 가진 CSV")
    parser.add_argument("--day", required=True, help="판정할 날 (YYYY-MM-DD)")
    parser.add_argument("--items", default="", help="항목 목록의 이름을 쉼표로")
    parser.add_argument("--floor", default="", help="항목=퍼센트 를 쉼표로. 그 항목의 밴드를 기준의 그 퍼센트보다 좁히지 않는다")
    args = parser.parse_args()
    try:
        day = date.fromisoformat(args.day)
    except ValueError:
        fail(f"--day 는 YYYY-MM-DD 로 쓴다: {args.day!r}")
    cells, has_done, later, merged = read_cells(args.csv_path, day)
    if not cells:
        fail(f"{day} 까지의 행이 하나도 없다. --day 와 조회 기간을 본다")
    listed = [name.strip() for name in args.items.split(",") if name.strip()]
    items = listed + sorted({item for item, _ in cells} - set(listed))
    floors = {}
    for part in (p.strip() for p in args.floor.split(",") if p.strip()):
        name, sep, pct = part.partition("=")
        if not sep or not name.strip():
            fail(f"--floor 는 항목=퍼센트 로 쓴다: {part!r}")
        if name.strip() not in items:
            fail(f"--floor 의 항목이 목록에도 자료에도 없다: {name.strip()!r}")
        floors[name.strip()] = number(pct.strip(), f"--floor {name.strip()}") / 100
    start = max(min(when for _, when in cells), day - timedelta(days=28))
    days = [start + timedelta(days=i) for i in range((day - start).days + 1)]
    index = {when: i for i, when in enumerate(days)}
    present = {when for _, when in cells}
    empty = {when for when in days if when not in present}   # 어느 항목에도 행이 없는 날

    scale, weekly, ratio, notes = [], [], [], []
    filled = 0
    for item in items:
        series = [cells.get((item, when), (0.0, 0.0))[0] for when in days]
        dones = [cells.get((item, when), (0.0, 0.0))[1] for when in days]
        absent = {when for when in days if (item, when) not in cells and when not in empty}
        filled += len(absent)
        y = series[-1]
        slots = [when for when in (day - timedelta(days=7 * k) for k in range(1, 5)) if when >= start]
        base = [series[index[when]] for when in slots if when not in empty]
        med = statistics.median(base) if base else 0.0
        floor = floors.get(item, 0.0)
        band = max(2 * math.sqrt(med), floor * med)
        seen = [when for when, value in zip(days, series) if value > 0]
        dead_week = bool(seen) and not any(series[-7:])
        if y == 0 and (med > 0 or dead_week or (not slots and seen) or (not seen and item in listed)):
            verdict = "끊김"
            if seen:
                notes.append(f"{item}: 끊김. 마지막으로 값이 있던 날 {seen[-1]} ({(day - seen[-1]).days}일째 0).")
            else:
                notes.append(f"{item}: 끊김. 격자 안에 값이 있는 날이 없다. 이름이 목록과 같은지, 언제부터 없는지 더 앞에서 찾는다.")
        elif len(base) < MIN_BASE or (med == 0 and y > 0):
            verdict = "판정 불가"
            notes.append(f"{item}: 판정 불가. 같은 요일 값 {len(base)}개, 중앙값 {fmt(med)}.")
        elif med > 0 and y <= med / 2:
            verdict = "급감"
        elif abs(y - med) > band:
            verdict = "밴드 밖"
        else:
            verdict = "정상"
        if len(base) >= MIN_BASE and med > 0:
            mean = sum(base) / len(base)
            if abs(mean - med) / med >= 0.10:
                notes.append(f"{item}: 기준 구간에 튄 날이 있다. 같은 요일 중앙값 {fmt(med)}, 평균 {fmt(round(mean, 1))} ({change(mean, med)}).")
        week_ago = series[-8] if len(series) >= 8 and days[-8] not in empty else None
        if verdict == "정상" and week_ago and abs(y - week_ago) > max(2 * math.sqrt(week_ago), floor * week_ago):
            notes.append(f"{item}: D-7({fmt(week_ago)}) 대비로는 밴드 밖이나 같은 요일 중앙값으로는 정상이다. 판정은 중앙값을 따른다.")
        zero = [when for when in odd_zeros(days, series)
                if when not in empty and (not seen or when < seen[-1])]
        if zero:
            lost = sum(1 for when in zero if when in absent)
            notes.append(f"{item}: 값이 있던 날들 사이에 0 인 날이 있다. {spans(zero)} ({len(zero)}일, 그중 행 없음 {lost}일).")
        scale.append("| {} | {} | {} | {} | {} | {} | {} |".format(
            item, fmt(y),
            f"{fmt(series[-2])}→{fmt(y)} ({change(y, series[-2])})"
            if len(series) >= 2 and days[-2] not in empty else "-",
            f"{fmt(med)} (±{fmt(round(band))}, {len(base)}개)" if base else "-",
            verdict,
            f"{fmt(week_ago)} ({change(y, week_ago)})" if week_ago is not None else "-",
            " · ".join("?" if when in empty else fmt(value) for when, value in zip(days[-7:], series[-7:]))))

        weeks = []      # 최근 7일, 직전 7일, 그 앞 7일의 합. 빈 날이 끼었거나 자료가 모자라면 None
        for k in range(3):
            low, high = len(series) - 7 * (k + 1), len(series) - 7 * k
            known = low >= 0 and not any(when in empty for when in days[low:high])
            weeks.append(sum(series[low:high]) if known else None)
        week_verdict, week_band = "판정 불가", None
        if weeks[0] is not None and weeks[1]:
            week_band = max(2 * math.sqrt(weeks[0] + weeks[1]), floor * weeks[1])
            week_verdict = "밴드 밖" if abs(weeks[0] - weeks[1]) > week_band else "정상"
        if len(series) >= 14:
            weekly.append("| {} | {} | {} | {} | {} |".format(
                item,
                "-" if weeks[0] is None else fmt(weeks[0]) + (f" ({change(weeks[0], weeks[1])})" if weeks[1] else ""),
                "-" if weeks[1] is None else fmt(weeks[1]) + (f" (±{fmt(round(week_band))})" if week_band else ""),
                "-" if weeks[2] is None else fmt(weeks[2]), week_verdict))
        if not empty and (verdict in ("급감", "밴드 밖") or (week_verdict == "밴드 밖" and verdict != "끊김")):
            shift = level_shift(series)
            if shift:
                cut, span, before, after = shift
                notes.append(f"{item}: 수준이 바뀐 경계 후보 {days[cut]}. 그날부터 {span}일 합 {fmt(after)}, "
                             f"한 주 전 같은 요일들의 합 {fmt(before)} ({change(after, before)}).")

        if has_done:
            day_ratio = f"{dones[-1] / y * 100:.1f}% ({fmt(dones[-1])}/{fmt(y)})" if y else "-"
            if len(series) < 14 or any(when in empty for when in days[-14:]):
                ratio.append(f"| {item} | {day_ratio} | - | - | - | 판정 불가 |")
                continue
            n1, k1 = sum(series[-7:]), sum(dones[-7:])
            n0, k0 = sum(series[-14:-7]), sum(dones[-14:-7])
            shown = [f"{k / n * 100:.1f}% ({fmt(k)}/{fmt(n)})" if n else "-" for k, n in ((k1, n1), (k0, n0))]
            if not n1 or not n0 or k1 > n1 or k0 > n0:
                gap_text, ratio_verdict = "-", "판정 불가"
                if k1 > n1 or k0 > n0:
                    notes.append(f"{item}: done 이 count 보다 크다. 분자와 분모를 같은 단위로 셌는지 본다.")
            else:
                p1, p0 = k1 / n1, k0 / n0
                width = 2 * math.sqrt(p1 * (1 - p1) / n1 + p0 * (1 - p0) / n0) * 100
                gap_text = f"{signed((p1 - p0) * 100)}%p (±{width:.1f}%p)"
                if min(n1, n0) < SMALL_N:
                    ratio_verdict = "표본 작음"
                else:
                    ratio_verdict = "밴드 밖" if abs(p1 - p0) * 100 > width else "차이 없음"
            ratio.append(f"| {item} | {day_ratio} | {shown[0]} | {shown[1]} | {gap_text} | {ratio_verdict} |")

    print(f"판정일 {day} ({WEEKDAYS[day.weekday()]}) · 격자 {days[0]} ~ {day} ({len(days)}일 × {len(items)}항목) · "
          f"행이 없어 0 으로 채운 칸 {filled}개")
    if day in empty:
        print("판정일에 행이 하나도 없다. 적재가 끝났는지 본다. 끝났는데도 없으면 모든 항목이 끊긴 것이다.")
    if empty:
        print(f"어느 항목에도 행이 없는 날 {len(empty)}일: {spans(sorted(empty))}. 조회가 이 날들을 담았는지 본다. "
              "이 날들은 기준선에서 뺐고, 이 날이 낀 주간 합계와 비율은 판정 불가로 뒀다.")
    if later:
        print(f"판정일 뒤의 행 {later}개는 덜 쌓인 날이라 뺐다.")
    if merged:
        print(f"날짜와 항목이 같은 행 {merged}개는 더했다. 사람 수를 센 값이면 더하면 안 되니 쿼리를 본다.")
    if not listed:
        print("--items 를 주지 않았다. 기간 내내 행이 없는 항목은 여기에 나오지 않는다.")
    if floors:
        print("평소 폭을 준 항목: " + ", ".join(f"{item} {fmt(round(value * 100, 1))}%" for item, value in floors.items()))
    print("\n## 규모\n")
    print("| 항목 | 판정일 | 전일 대비 | 같은 요일 중앙값(±밴드, 기준 수) | 판정 | D-7 대비 | 최근 7일 |")
    print("|---|---|---|---|---|---|---|")
    print("\n".join(scale))
    if weekly:
        print("\n## 주간 합계\n")
        print("| 항목 | 최근 7일 (직전 대비) | 직전 7일(±밴드) | 그 앞 7일 | 판정 |")
        print("|---|---|---|---|---|")
        print("\n".join(weekly))
    if ratio:
        print("\n## 비율 (done/count)\n")
        print("| 항목 | 판정일 | 최근 7일 | 직전 7일 | 차이(±밴드) | 판정 |")
        print("|---|---|---|---|---|---|")
        print("\n".join(ratio))
    if notes:
        print("\n## 덧붙일 줄\n")
        print("\n".join(f"- {note}" for note in notes))


if __name__ == "__main__":
    main()
